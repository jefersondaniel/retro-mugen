//! The `react` tactic as a keep-out sweeper (`on=keepout`).
//!
//! It plays the way a person beat the level-8 computer: it keeps a gap a little longer than its
//! own sweep reaches, crouching with down and back held (a crouching guard against whatever comes,
//! as the fight raises a guard when back is held and an attack comes); when the gap closes below
//! its band with no attack seen, it walks back until it is in band again (cornered, it stays and
//! guards); and it sweeps, with its longest low, on what it sees of the computer, late by its
//! reaction delay:
//! (a) the computer coming in on the ground into its sweep's reach plus a step (anticipation: the
//!     sweep is timed for when the approach seen will bring it in reach);
//! (b) the computer in the recovery of an attack that touched nothing, within reach (a reaction);
//! (c) the computer coming down from a jump within reach (anticipation: timed to be active on the
//!     tick after the touchdown forecast, plus `land_at`);
//! (d) the computer getting up within reach (anticipation: timed to be active on its first tick
//!     out of the getting-up state, forecast from the lying time as the fight counts it and the getting-up animation's length, plus `getup_at`).
//! Every N ticks without contact it walks back a step to draw the computer in; far beyond its band
//! it walks in. Variants (keys of the setting): its delay, the band, which cues, a delay of every
//! sweep after its cue, a throw against a crouching guard held in reach, a feint into reach and
//! out (ending in a retreat, a throw or a high strike), pressure after a guarded sweep, and a
//! switch to the base tactic after a number of fought ticks of each round.
//!
//! It reads the computer's state as the other scripts do (the true fight, kept and read late), its
//! own body as it is, and both catalogs. It presses ordinary buttons through the template's held
//! entry. What it counts ([`KeepOutTally`]) is from the fight as it is and steers nothing.

use mugen_characters::{AttackKind, MoveCatalog, Stance};
use mugen_expressions::{cell, MoveType, StateType};
use mugen_fight::{is_common_guard_state, Player};
use mugen_input::{ButtonSet, PlayerButton};

use super::{starts_from_control, HeldEntry, HeldHistory, PickedMove, SeenBody, GUARD_SHAKEN, LEAST_QUIET_TICKS};

/// The least reaction delay a keep-out setting may ask for (the fastest variant).
pub const KEEP_OUT_LEAST_DELAY: u8 = 8;
/// How many ticks of the computer's body are kept: more than the latest sight and one more.
const KEPT: usize = 64;
/// The band's edges past its sweep's reach, in written units, by default, and the near and far variants'.
const BAND_FROM: i16 = 30;
const BAND_TO: i16 = 150;
const NEAR_BAND: (i16, i16) = (0, 90);
const FAR_BAND: (i16, i16) = (90, 210);
/// Without contact for this many ticks it walks back a step, held this many ticks.
const DRAW_EVERY: u16 = 240;
const DRAW_STEP_TICKS: u8 = 15;
/// A walk back held this many ticks that carried its player less than half a unit a tick: cornered.
const CORNERED_AFTER: u8 = 8;
const STUCK_PER_TICK: f64 = 0.5;
/// How far from where it got stuck it must be before it walks back again, in written units.
const OUT_OF_CORNER: f64 = 40.0;
/// A sweep's first active tick on a landing is this many ticks after the touchdown forecast.
const LAND_AT: i8 = 2;
/// A sweep's first active tick on a rise is this many ticks after the getting-up animation ends: the stock common
/// getting-up state keeps strikes off its player for 3 ticks from its animation's end (NotHitBy SCA, time 3), so this
/// is the first tick a strike can hit.
const GETUP_AT: i8 = 3;
/// The computer counts as coming in when it moves toward at least this fast, in game units a tick.
const COMING_IN_SPEED: f64 = 0.5;
/// A crouching guard held in reach this many seen ticks draws the throw (`throw=1`).
const THROW_AFTER: u8 = 20;
/// The feint: how often, and how far inside its sweep's reach it steps, in written units.
const FEINT_EVERY: u16 = 180;
const FEINT_INSIDE: f64 = 10.0;
/// A throw is pressed this much nearer than its triggers ask, in game units, to be sure of them.
const THROW_SPARE: f64 = 1.0;
/// An answer that never comes out is given up after this many ticks.
const PRESS_GIVE_UP: u32 = 40;
/// What came of a sweep is followed this many ticks from its state at most.
const FOLLOW_TICKS: u32 = 60;
/// How fast its own character falls is taken from the other side's fall, in game units a tick each tick, at least.
const SLOWEST_FALL: f64 = 0.01;
/// A body landing is forecast this many ticks ahead at most.
const FORECAST_MOST: u32 = 120;
/// The first state of a run forward and the last of the common dash states, as the stock common states number them.
const DASH_STATES: std::ops::RangeInclusive<i32> = 100..=105;
/// The walking state, as the stock common states number it.
const WALKING: i32 = 20;
/// The getting-up state, as the stock common states number it.
const GETTING_UP: i32 = 5120;
const LYING: i32 = 5110;
/// A hit this many ticks after the computer was last in the air by its own jump finds it
/// landing; this many after it was getting up, rising (the instruments' rising window).
const LANDED_WITHIN: u32 = 10;
const ROSE_WITHIN: u32 = 20;
/// Moving faster than this on the ground, in game units a tick, is walking.
const WALKING_SPEED: f64 = 0.5;
/// What the computer was doing on the tick before a sweep hit it: landing from its own
/// jump toward him, landing from another of its own jumps, rising, in an attack, walking or dashing, guarding, standing.
pub const DOINGS: usize = 7;
const DOING_NAMES: [&str; DOINGS] = [
    "jump_in",
    "jump_other",
    "rising",
    "attack",
    "walking",
    "guarding",
    "standing",
];

/// A throw on a rise is pressed to be first active this many ticks after the getting-up
/// state's end is forecast: the stock common getting-up state keeps throws off its player for 12 ticks from its
/// animation's end (NotHitBy NT, ST, HT, time 12, at AnimTime 0), and the fight clears that slot on the 12th tick after
/// (README section 1).
const THROW_AT: i8 = 12;
/// The clock switch's default tick of a round (a parameter; set per run).
const CUE_SWITCH_AT: u16 = 1600;
/// While it doesn't punish, no sweep is begun on a sight this many ticks or fewer after the
/// computer was seen touch down or leave its getting-up state (the diagnosis's landing window).
const QUIET_AFTER: u32 = 20;

thread_local! {
    /// The state of the last move of the fixture's that came out, its cue's letter
    /// ('-' none) and the tick it was aimed at, on the fixture's own clock.
    pub static LAST_CUE: std::cell::Cell<(i32, u8, u32)> = const { std::cell::Cell::new((0, b'-', 0)) };
    /// The fixture's fought ticks of this round, whether it punishes landings and rises now,
    /// and its clock switch (0 none, 1 stop, 2 start, 3 never), for the watch to read.
    pub static KO_NOW: std::cell::Cell<(u32, bool, u8)> = const { std::cell::Cell::new((0, true, 0)) };
}

/// A clock-driven switch of the landing and rise cues.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum CueSwitch {
    /// The cues the setting names, throughout.
    #[default]
    None,
    /// Landing and rise cues until the switch tick of each round, then none of them.
    Stop,
    /// None of them until the switch tick, then the cues the setting names.
    Start,
    /// Never the landing and rise cues (the same spacing and quiet rule as the switches while off).
    Never,
}

impl CueSwitch {
    fn number(self) -> u8 {
        match self {
            CueSwitch::None => 0,
            CueSwitch::Stop => 1,
            CueSwitch::Start => 2,
            CueSwitch::Never => 3,
        }
    }
}

/// What a cue is: one of four.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Cue {
    Arrival,
    Whiff,
    Landing,
    Rise,
    /// A second attack after a guarded sweep.
    Pressure,
}

impl Cue {
    const ALL: [Cue; 5] = [Cue::Arrival, Cue::Whiff, Cue::Landing, Cue::Rise, Cue::Pressure];

    fn index(self) -> usize {
        self as usize
    }

    fn letter(self) -> char {
        ['a', 'b', 'c', 'd', 'p'][self.index()]
    }
}

/// How a feint ends once inside its sweep's reach.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum FeintEnd {
    #[default]
    Retreat,
    Throw,
    High,
}

/// The keep-out setting.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct KeepOutSetting {
    /// The band's edges past its sweep's reach, in written units.
    pub band_from: i16,
    pub band_to: i16,
    /// Which cues it sweeps on: a, b, c, d as bits 0..3.
    pub cues: u8,
    /// A step past its sweep's reach that an approach is answered from, in written units; `None`: the computer's own
    /// walk over the sweep's lead.
    pub step: Option<u16>,
    pub draw_every: u16,
    pub draw_ticks: u8,
    pub land_at: i8,
    pub getup_at: i8,
    /// Ticks every sweep is put off after the moment its cue names.
    pub sweep_delay: u8,
    pub throw: bool,
    pub throw_after: u8,
    /// Every this many ticks without contact a feint into reach (0: none), and how it ends.
    pub feint: u16,
    pub feint_end: FeintEnd,
    pub pressure: bool,
    /// After this many fought ticks of a round the base tactic plays instead (0: never).
    pub switch_at: u16,
    /// The rise loop: a rise is answered on any sight of the computer lying (not only the
    /// first), wherever it lies, walking in during its lying time.
    pub follow: bool,
    /// Ticks the rise's attack alone is put off.
    pub rise_delay: u8,
    /// A rise is answered with its quickest standing throw, first active `throw_at` ticks after the getting-up's end.
    pub rise_throw: bool,
    pub throw_at: i8,
    /// It never moves: crouching with down and back held, sweeping on its cues from where it stands.
    pub still: bool,
    /// The clock switch of the landing and rise cues, at this many fought ticks of each round.
    pub cue_switch: CueSwitch,
    pub cue_switch_at: u16,
}

impl Default for KeepOutSetting {
    fn default() -> Self {
        Self {
            band_from: BAND_FROM,
            band_to: BAND_TO,
            cues: 0b1111,
            step: None,
            draw_every: DRAW_EVERY,
            draw_ticks: DRAW_STEP_TICKS,
            land_at: LAND_AT,
            getup_at: GETUP_AT,
            sweep_delay: 0,
            throw: false,
            throw_after: THROW_AFTER,
            feint: 0,
            feint_end: FeintEnd::Retreat,
            pressure: false,
            switch_at: 0,
            follow: false,
            rise_delay: 0,
            rise_throw: false,
            throw_at: THROW_AT,
            still: false,
            cue_switch: CueSwitch::None,
            cue_switch_at: CUE_SWITCH_AT,
        }
    }
}

impl KeepOutSetting {
    /// Reads one key of a keep-out setting; `false` when the key isn't one of them.
    pub fn read(&mut self, key: &str, value: &str) -> Result<bool, String> {
        let number = |value: &str| {
            value
                .parse::<i32>()
                .map_err(|_| format!("{key}={value} isn't a number"))
        };
        match key {
            "band" => {
                (self.band_from, self.band_to) = match value {
                    "near" => NEAR_BAND,
                    "far" => FAR_BAND,
                    "default" => (BAND_FROM, BAND_TO),
                    _ => return Err(format!("band={value} is neither near, far nor default")),
                }
            }
            "band_from" => self.band_from = number(value)? as i16,
            "band_to" => self.band_to = number(value)? as i16,
            "cues" => {
                let mut cues = 0;
                for letter in value.chars() {
                    cues |= match letter {
                        'a' => 1,
                        'b' => 2,
                        'c' => 4,
                        'd' => 8,
                        _ => return Err(format!("cues={value}: {letter} isn't a cue")),
                    };
                }
                self.cues = cues;
            }
            "step" if value == "walk" => self.step = None,
            "step" => self.step = Some(number(value)?.clamp(0, u16::MAX as i32) as u16),
            "draw_every" => self.draw_every = number(value)?.clamp(0, u16::MAX as i32) as u16,
            "draw_ticks" => self.draw_ticks = number(value)?.clamp(0, u8::MAX as i32) as u8,
            "land_at" => self.land_at = number(value)?.clamp(i8::MIN as i32, i8::MAX as i32) as i8,
            "getup_at" => self.getup_at = number(value)?.clamp(i8::MIN as i32, i8::MAX as i32) as i8,
            "sweep_delay" => self.sweep_delay = number(value)?.clamp(0, u8::MAX as i32) as u8,
            "throw" => self.throw = number(value)? != 0,
            "throw_after" => self.throw_after = number(value)?.clamp(1, u8::MAX as i32) as u8,
            "feint" => self.feint = number(value)?.clamp(0, u16::MAX as i32) as u16,
            "feint_end" => {
                self.feint_end = match value {
                    "retreat" => FeintEnd::Retreat,
                    "throw" => FeintEnd::Throw,
                    "high" => FeintEnd::High,
                    _ => return Err(format!("feint_end={value} is neither retreat, throw nor high")),
                }
            }
            "pressure" => self.pressure = number(value)? != 0,
            "switch_at" => self.switch_at = number(value)?.clamp(0, u16::MAX as i32) as u16,
            "follow" => self.follow = number(value)? != 0,
            "rise_delay" => self.rise_delay = number(value)?.clamp(0, u8::MAX as i32) as u8,
            "rise_throw" => self.rise_throw = number(value)? != 0,
            "throw_at" => self.throw_at = number(value)?.clamp(i8::MIN as i32, i8::MAX as i32) as i8,
            "still" => self.still = number(value)? != 0,
            "cue_switch" => {
                self.cue_switch = match value {
                    "none" => CueSwitch::None,
                    "stop" => CueSwitch::Stop,
                    "start" => CueSwitch::Start,
                    "never" => CueSwitch::Never,
                    _ => return Err(format!("cue_switch={value} is neither none, stop, start nor never")),
                }
            }
            "cue_switch_at" => self.cue_switch_at = number(value)?.clamp(0, u16::MAX as i32) as u16,
            _ => return Ok(false),
        }
        Ok(true)
    }

    pub fn text(&self) -> String {
        let cues: String = Cue::ALL[..4]
            .iter()
            .filter(|cue| self.cues & (1 << cue.index()) != 0)
            .map(|cue| cue.letter())
            .collect();
        format!(
            ",band_from={},band_to={},cues={},step={},draw_every={},draw_ticks={},land_at={},getup_at={},sweep_delay={},throw={},throw_after={},feint={},feint_end={},pressure={},switch_at={}",
            self.band_from,
            self.band_to,
            if cues.is_empty() { "-".to_string() } else { cues },
            self.step.map_or("walk".to_string(), |step| step.to_string()),
            self.draw_every,
            self.draw_ticks,
            self.land_at,
            self.getup_at,
            self.sweep_delay,
            self.throw as u8,
            self.throw_after,
            self.feint,
            match self.feint_end {
                FeintEnd::Retreat => "retreat",
                FeintEnd::Throw => "throw",
                FeintEnd::High => "high",
            },
            self.pressure as u8,
            self.switch_at
        ) + &self.repair_text()
    }

    /// Its keys, said only when one differs from the default, so that the older settings'
    /// lines read as they did.
    fn repair_text(&self) -> String {
        let default = KeepOutSetting::default();
        let same = (
            self.follow,
            self.rise_delay,
            self.rise_throw,
            self.throw_at,
            self.still,
            self.cue_switch,
            self.cue_switch_at,
        ) == (
            default.follow,
            default.rise_delay,
            default.rise_throw,
            default.throw_at,
            default.still,
            default.cue_switch,
            default.cue_switch_at,
        );
        if same {
            return String::new();
        }
        format!(
            ",follow={},rise_delay={},rise_throw={},throw_at={},still={},cue_switch={},cue_switch_at={}",
            self.follow as u8,
            self.rise_delay,
            self.rise_throw as u8,
            self.throw_at,
            self.still as u8,
            ["none", "stop", "start", "never"][self.cue_switch.number() as usize],
            self.cue_switch_at
        )
    }

    /// Whether it punishes landings and rises after `round_ticks` fought ticks of a round.
    fn punishes_at(&self, round_ticks: u32) -> bool {
        match self.cue_switch {
            CueSwitch::None => true,
            CueSwitch::Stop => round_ticks <= self.cue_switch_at as u32,
            CueSwitch::Start => round_ticks > self.cue_switch_at as u32,
            CueSwitch::Never => false,
        }
    }

    fn sweeps_on(&self, cue: Cue) -> bool {
        cue == Cue::Pressure || self.cues & (1 << cue.index()) != 0
    }

    /// As `sweeps_on`, with the landing and rise cues off while it doesn't punish.
    fn sweeps_on_now(&self, cue: Cue, punishing: bool) -> bool {
        self.sweeps_on(cue) && (punishing || !matches!(cue, Cue::Landing | Cue::Rise))
    }
}

/// The counts of one cue.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct CueCounts {
    /// Its condition met on the late sight.
    pub met: u32,
    /// Of those, with its player free on the ground and nothing else under way.
    pub free: u32,
    pub attempted: u32,
    /// Attempted where its delay leaves room for it (the sweep can be active before the moment passes), and not.
    pub feasible: u32,
    pub out: u32,
    pub hit: u32,
    pub guarded: u32,
    pub missed: u32,
    /// Of the infeasible ones: out, hit.
    pub late_out: u32,
    pub late_hit: u32,
    /// The sweep's first active tick less the tick aimed at, summed, and how many were summed.
    pub timing_error: i32,
    pub timed: u32,
    /// Opportunities not met for want of a move to press.
    pub unavailable: u32,
}

impl CueCounts {
    fn text(&self, letter: char) -> String {
        format!(
            "k{letter}_met {} k{letter}_free {} k{letter}_attempted {} k{letter}_feasible {} k{letter}_out {} k{letter}_hit {} k{letter}_guarded {} k{letter}_missed {} k{letter}_late_out {} k{letter}_late_hit {} k{letter}_timing_error {} k{letter}_timed {} k{letter}_unavailable {}",
            self.met, self.free, self.attempted, self.feasible, self.out, self.hit, self.guarded, self.missed, self.late_out,
            self.late_hit, self.timing_error, self.timed, self.unavailable
        )
    }
}

/// What the keep-out sweeper counted in a match.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct KeepOutTally {
    pub cues: [CueCounts; 5],
    /// Fought ticks; of them free on the ground; in band; below it; above it; cornered.
    pub fought: u32,
    pub free: u32,
    pub in_band: u32,
    pub below: u32,
    pub above: u32,
    pub cornered: u32,
    pub retreat_ticks: u32,
    pub approach_ticks: u32,
    pub draws: u32,
    pub feints: u32,
    pub feint_ends: u32,
    pub throws_due: u32,
    pub throws_out: u32,
    pub throws_hit: u32,
    pub highs_due: u32,
    pub highs_unavailable: u32,
    pub highs_out: u32,
    pub highs_hit: u32,
    pub highs_guarded: u32,
    pub switched_ticks: u32,
    /// Rises whose aim was put right when the getting up was seen begin.
    pub rise_reaimed: u32,
    /// No long low in its catalog: it sweeps with its heaviest crouching strike instead (or nothing).
    pub no_long_low: u32,
    pub sweep_reach: i32,
    /// Sweeps of each cue that hit, by what the computer was doing (DOINGS).
    pub residual: [[u32; DOINGS]; 5],
}

impl KeepOutTally {
    /// The KOR line's fields.
    pub fn residual_text(&self) -> String {
        let mut fields = Vec::new();
        for cue in Cue::ALL {
            for (doing, name) in DOING_NAMES.iter().enumerate() {
                fields.push(format!(
                    "r{}_{} {}",
                    cue.letter(),
                    name,
                    self.residual[cue.index()][doing]
                ));
            }
        }
        fields.join(" ")
    }

    pub fn text(&self) -> String {
        let cues: Vec<String> = Cue::ALL
            .iter()
            .map(|cue| self.cues[cue.index()].text(cue.letter()))
            .collect();
        format!(
            "{} k_fought {} k_free {} k_in_band {} k_below {} k_above {} k_cornered {} k_retreat {} k_approach {} k_draws {} k_feints {} k_feint_ends {} k_throws_due {} k_throws_out {} k_throws_hit {} k_highs_due {} k_highs_unavailable {} k_highs_out {} k_highs_hit {} k_highs_guarded {} k_switched {} k_rise_reaimed {} k_no_long_low {} k_sweep_reach {}",
            cues.join(" "),
            self.fought, self.free, self.in_band, self.below, self.above, self.cornered, self.retreat_ticks,
            self.approach_ticks, self.draws, self.feints, self.feint_ends, self.throws_due, self.throws_out, self.throws_hit,
            self.highs_due, self.highs_unavailable, self.highs_out, self.highs_hit, self.highs_guarded, self.switched_ticks, self.rise_reaimed,
            self.no_long_low, self.sweep_reach
        )
    }
}

/// The further counts, on a line of their own, so that the first line keeps its form. From
/// the fight as it is; they steer nothing.
#[derive(Clone, Copy, Default, Debug, PartialEq, Eq)]
pub struct KeepOutRepairTally {
    /// Each sight of the computer coming to lie down, and on it: its buttons going in, another answer under way, the
    /// rise already answered, lying beyond the band's gate, no getting-up length known; the axis gap then (summed).
    pub lying_seen: u32,
    pub lying_entering: u32,
    pub lying_busy: u32,
    pub lying_answered: u32,
    pub lying_far: u32,
    pub lying_no_getup: u32,
    pub lying_gap_sum: u64,
    /// The getting-up's end as the fight had it, less the tick forecast for it (summed), for the rises it answered.
    pub up_error_sum: i32,
    pub up_error_n: u32,
    /// Rise throws: due, pressed, out, captured, given up (out of reach or no throw), and their first active tick less
    /// the getting-up's end as the fight had it (summed).
    pub throws_due: u32,
    pub throws_pressed: u32,
    pub throws_out: u32,
    pub throws_captured: u32,
    pub throws_unavailable: u32,
    /// Its moment passed while it was hit, guarding or in the air.
    pub throws_beaten: u32,
    pub throw_after_up_sum: i32,
    pub throw_after_up_n: u32,
    /// Fought ticks punishing and not; landing and rise cues met while not punishing; sweeps not begun for the quiet
    /// rule.
    pub punishing_ticks: u32,
    pub sparing_ticks: u32,
    pub withheld: u32,
    pub quiet_skips: u32,
}

impl KeepOutRepairTally {
    pub fn text(&self) -> String {
        format!(
            "r_lying_seen {} r_lying_entering {} r_lying_busy {} r_lying_answered {} r_lying_far {} r_lying_no_getup {} r_lying_gap_sum {} r_up_error_sum {} r_up_error_n {} t_due {} t_pressed {} t_out {} t_captured {} t_unavailable {} t_beaten {} t_after_up_sum {} t_after_up_n {} s_punishing {} s_sparing {} s_withheld {} s_quiet_skips {}",
            self.lying_seen, self.lying_entering, self.lying_busy, self.lying_answered, self.lying_far, self.lying_no_getup,
            self.lying_gap_sum, self.up_error_sum, self.up_error_n, self.throws_due, self.throws_pressed, self.throws_out,
            self.throws_captured, self.throws_unavailable, self.throws_beaten, self.throw_after_up_sum, self.throw_after_up_n, self.punishing_ticks,
            self.sparing_ticks, self.withheld, self.quiet_skips
        )
    }
}

/// The computer's body as kept, with what the screen shows of whether its attack touched and how long its state ran.
#[derive(Clone, Copy, Default, Debug)]
struct Kept {
    body: SeenBody,
    touched: bool,
    time: i32,
    /// The lying time as the fight counts it.
    recover: i32,
}

/// The moves it presses, picked once from its catalog.
#[derive(Clone, Copy, Default)]
struct Picks {
    digest: u64,
    picked: bool,
    sweep: Option<PickedMove>,
    long_low: bool,
    quick_low: Option<PickedMove>,
    quickest: Option<PickedMove>,
    throw: Option<PickedMove>,
    high: Option<PickedMove>,
}

fn pick(
    catalog: &MoveCatalog,
    wanted: impl Fn(&mugen_characters::MoveProfile, &mugen_characters::AttackProfile) -> bool,
    better: impl Fn(&mugen_characters::AttackProfile, &mugen_characters::AttackProfile) -> bool,
) -> Option<PickedMove> {
    let mut best: Option<(PickedMove, mugen_characters::AttackProfile)> = None;
    for (index, profile) in catalog.moves().iter().enumerate() {
        let Some(attack) = catalog.attack_of(profile) else {
            continue;
        };
        if profile.power_cost != 0
            || !profile.role.attacks()
            || !starts_from_control(catalog, profile)
            || !wanted(profile, attack)
        {
            continue;
        }
        if best.is_none_or(|(_, kept)| better(attack, &kept)) {
            best = Some((
                PickedMove {
                    index: index as u16,
                    reach: attack.reach.front,
                    power_cost: 0,
                },
                *attack,
            ));
        }
    }
    best.map(|(picked, _)| picked)
}

impl Picks {
    fn of(catalog: &MoveCatalog) -> Self {
        let strike = |attack: &mugen_characters::AttackProfile| attack.kind == AttackKind::Strike;
        // The longest low: made crouching, guarded only crouching; the longer, then the quicker.
        let long_low = pick(
            catalog,
            |profile, attack| profile.stance == Stance::Crouching && strike(attack) && attack.must_be_guarded_low(),
            |attack, kept| (attack.reach.front, -attack.startup) > (kept.reach.front, -kept.startup),
        );
        let heaviest_crouching = pick(
            catalog,
            |profile, attack| profile.stance == Stance::Crouching && strike(attack),
            |attack, kept| (attack.damage, attack.reach.front) > (kept.damage, kept.reach.front),
        );
        let quick_low = pick(
            catalog,
            |profile, attack| profile.stance == Stance::Crouching && strike(attack) && attack.must_be_guarded_low(),
            |attack, kept| (-attack.startup, attack.reach.front) > (-kept.startup, kept.reach.front),
        );
        let quickest = pick(
            catalog,
            |profile, attack| profile.stance != Stance::Air && strike(attack),
            |attack, kept| (-attack.startup, attack.reach.front) > (-kept.startup, kept.reach.front),
        );
        let throw = pick(
            catalog,
            |profile, attack| profile.stance == Stance::Standing && attack.kind == AttackKind::Throw,
            |attack, kept| (-attack.startup, attack.reach.front) > (-kept.startup, kept.reach.front),
        );
        let high = pick(
            catalog,
            |profile, attack| profile.stance == Stance::Standing && strike(attack) && attack.must_be_guarded_high(),
            |attack, kept| (-attack.startup, attack.reach.front) > (-kept.startup, kept.reach.front),
        );
        Self {
            digest: catalog.digest(),
            picked: true,
            sweep: long_low.or(heaviest_crouching),
            long_low: long_low.is_some(),
            quick_low: quick_low.or(quickest),
            quickest,
            throw,
            high,
        }
    }
}

/// What it is doing besides waiting.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Doing {
    #[default]
    Waiting,
    /// A press due when the sight's tick comes to `begin_at`, for `cue`. `throw` for a rise
    /// throw, and the getting-up's end forecast for a rise (0 otherwise).
    Due {
        cue: Cue,
        picked: PickedMove,
        begin_at: u32,
        aim: u32,
        feasible: bool,
        throw: bool,
        up_at: u32,
    },
    /// Its buttons going in.
    Entering {
        cue: Option<Cue>,
        picked: PickedMove,
        aim: u32,
        feasible: bool,
        since: u32,
        came: bool,
        from: i32,
        throw: bool,
    },
    /// Walking in to press `picked` (a throw or a high strike, or a rise's sweep) once in its reach.
    Approaching { picked: PickedMove, high: bool, since: u32 },
    /// A feint: in, then out.
    FeintIn { since: u32 },
    /// Walking back a step to draw the computer in.
    Drawing { ticks_left: u8 },
}

/// A sweep (or throw, or high strike) that came out, followed until it is over.
#[derive(Clone, Copy, Debug, Default)]
struct Followed {
    cue: Option<Cue>,
    state: i32,
    feasible: bool,
    throw: bool,
    high: bool,
    ticks: u32,
    hit: bool,
    guarded: bool,
    /// A rise throw.
    rise_throw: bool,
}

/// What the keep-out sweeper keeps between ticks. Plain values.
#[derive(Clone, Copy)]
pub struct KeepOutPlay {
    kept: [Kept; KEPT],
    ticks: u32,
    delay: u8,
    picks: Picks,
    doing: Doing,
    entry: HeldEntry,
    followed: Option<Followed>,
    /// Since the last contact either way.
    quiet_ticks: u32,
    /// The cues already answered: the attack seen (by when its state began), the flight, the rise, the arrival.
    whiff_answered: Option<u32>,
    flight_answered: bool,
    rise_answered: bool,
    arrival_armed: bool,
    /// A crouching guard seen held in reach, ticks.
    crouched_in_reach: u8,
    /// Walking back without moving, and where it got stuck.
    stuck_ticks: u8,
    stuck_at: Option<f64>,
    last_x: f64,
    /// Fought ticks of this round.
    round_ticks: u32,
    /// The setting asks for pressure after a guarded sweep.
    pressure_wanted: bool,
    /// The sight's tick the last feint began on.
    last_feint: u32,
    /// The computer's last tick in the air by its own jump (and whether it was going toward
    /// him then), its last tick getting up, and what it was doing on the tick before this one (DOINGS).
    computer_air_at: Option<(u32, bool)>,
    computer_rose_at: Option<u32>,
    computer_doing: usize,
    pub tally: KeepOutTally,
    /// The seen ticks of the computer's last touchdown and last getting-up end; the
    /// getting-up's end forecast for the rise answered, and whether the true computer was in its getting-up state.
    seen_landed: Option<u32>,
    seen_rose: Option<u32>,
    up_forecast: Option<u32>,
    up_end: Option<u32>,
    was_getting_up: bool,
    pub tally2: KeepOutRepairTally,
}

impl KeepOutPlay {
    pub fn new(delay: u8) -> Self {
        Self {
            kept: [Kept::default(); KEPT],
            ticks: 0,
            delay: delay.clamp(KEEP_OUT_LEAST_DELAY, (KEPT - 2) as u8),
            picks: Picks::default(),
            doing: Doing::Waiting,
            entry: HeldEntry::default(),
            followed: None,
            quiet_ticks: 0,
            whiff_answered: None,
            flight_answered: false,
            rise_answered: false,
            arrival_armed: true,
            crouched_in_reach: 0,
            stuck_ticks: 0,
            stuck_at: None,
            last_x: 0.0,
            round_ticks: 0,
            pressure_wanted: false,
            last_feint: 0,
            computer_air_at: None,
            computer_rose_at: None,
            computer_doing: DOINGS - 1,
            tally: KeepOutTally::default(),
            seen_landed: None,
            seen_rose: None,
            up_forecast: None,
            up_end: None,
            was_getting_up: false,
            tally2: KeepOutRepairTally::default(),
        }
    }

    /// Between rounds: everything but the counts and the picks starts again.
    pub fn between_rounds(&mut self) {
        if let Some(followed) = self.followed.take() {
            self.close(&followed);
        }
        *self = Self {
            tally: self.tally,
            tally2: self.tally2,
            picks: self.picks,
            ..Self::new(self.delay)
        };
    }

    fn late(&self, back: u32) -> Option<Kept> {
        let ago = self.delay as u32 + back;
        if self.ticks <= ago {
            return None;
        }
        Some(self.kept[(self.ticks - 1 - ago) as usize % KEPT])
    }

    /// One tick before the fight's: what to hold, `None` to let the base tactic play (after the switch), and whether an
    /// answer began. `fought`: the round is being fought.
    #[allow(clippy::too_many_arguments)]
    pub fn respond(
        &mut self,
        setting: &KeepOutSetting,
        me: &Player,
        other: &Player,
        mine: &MoveCatalog,
        theirs: &MoveCatalog,
        held: &HeldHistory,
        my_front: f64,
        their_front: f64,
        their_fall: f64,
        their_walk: f64,
        their_getup: i32,
        unit: f64,
        fought: bool,
        _my_walk: f64,
    ) -> (Option<ButtonSet>, bool) {
        if !self.picks.picked || self.picks.digest != mine.digest() {
            self.picks = Picks::of(mine);
        }
        self.pressure_wanted = setting.pressure;
        let touched = other.cells[cell::MOVE_CONTACT] != 0;
        self.kept[self.ticks as usize % KEPT] = Kept {
            body: SeenBody::of(other),
            touched,
            time: other.time(),
            recover: other.get_hit.recover_time,
        };
        self.ticks += 1;
        if fought {
            self.round_ticks += 1;
        }
        let now = self.ticks;
        // Whether it punishes landings and rises now, said for the watch; and, from the
        // fight as it is (counts only), when the computer's getting up ended against the tick forecast for it.
        let punishing = setting.punishes_at(self.round_ticks);
        KO_NOW.with(|cell| cell.set((self.round_ticks, punishing, setting.cue_switch.number())));
        if fought {
            if punishing {
                self.tally2.punishing_ticks += 1;
            } else {
                self.tally2.sparing_ticks += 1;
            }
        }
        let getting_up_now = other.state_number() == GETTING_UP;
        if self.was_getting_up && !getting_up_now {
            self.up_end = Some(now);
            if let Some(up_at) = self.up_forecast.take() {
                if fought {
                    self.tally2.up_error_sum += now as i32 - up_at as i32;
                    self.tally2.up_error_n += 1;
                }
            }
        }
        self.was_getting_up = getting_up_now;
        self.tally.no_long_low = (!self.picks.long_low) as u32;
        let Some(sweep) = self.picks.sweep else {
            self.tally.no_long_low = 1;
            return (Some(ButtonSet::EMPTY), false);
        };
        let sweep_profile = &mine.moves()[sweep.index as usize];
        let sweep_attack = mine.attack_of(sweep_profile).copied();
        self.tally.sweep_reach = sweep.reach;
        let lead = sweep_profile.ticks_to_enter as i32 + sweep_attack.map_or(0, |attack| attack.startup);
        let reach = sweep.reach as f64 + their_front;
        let band = (
            sweep.reach as f64 + setting.band_from as f64 * unit,
            sweep.reach as f64 + setting.band_to as f64 * unit,
        );
        // What the computer is doing now, kept for the tick after (counts only).
        let doing_now = self.computer_doing_now(me, other);
        // Its rise throw's lead and how near it is pressed from.
        let throw_lead = self.picks.throw.map_or(0, |throw| lead_of(mine, throw));
        // Each sight of the computer coming to lie down, and what stood in the rise cue's way
        // (counts only).
        if fought {
            if let (Some(seen), Some(before)) = (self.late(0), self.late(1)) {
                if seen.body.state == LYING && before.body.state != LYING {
                    let gap = (seen.body.x - me.position.x).abs();
                    self.tally2.lying_seen += 1;
                    self.tally2.lying_gap_sum += gap.round().max(0.0) as u64;
                    match self.doing {
                        Doing::Entering { .. } => self.tally2.lying_entering += 1,
                        Doing::Waiting | Doing::Drawing { .. } | Doing::FeintIn { .. } => {}
                        _ => self.tally2.lying_busy += 1,
                    }
                    self.tally2.lying_answered += self.rise_answered as u32;
                    self.tally2.lying_far += (gap > band.1 + their_front) as u32;
                    self.tally2.lying_no_getup += (their_getup <= 0) as u32;
                }
            }
        }
        // With `follow`, each knockdown is a rise of its own: the rise is answered again
        // on the first sight of it coming to lie down, whatever this tick is spent on (the older rule cleared it only
        // on a sight of it free, which falls while its own buttons for the last rise go in).
        if setting.follow {
            if let (Some(seen), Some(before)) = (self.late(0), self.late(1)) {
                if seen.body.state == LYING && before.body.state != LYING {
                    self.rise_answered = false;
                }
            }
        }
        // What came of what came out, from the fight as it is.
        if fought {
            self.follow(me, other);
            let contact = me.move_type() == MoveType::BeingHit
                || GUARD_SHAKEN.contains(&me.state_number())
                || other.move_type() == MoveType::BeingHit
                || GUARD_SHAKEN.contains(&other.state_number());
            self.quiet_ticks = if contact { 0 } else { self.quiet_ticks + 1 };
        }
        self.computer_doing = doing_now;
        // After the switch the base tactic plays.
        if setting.switch_at > 0 && self.round_ticks > setting.switch_at as u32 {
            if fought {
                self.tally.switched_ticks += 1;
            }
            return (None, false);
        }
        let toward_right = other.position.x >= me.position.x;
        let (toward, away) = if toward_right {
            (PlayerButton::Right, PlayerButton::Left)
        } else {
            (PlayerButton::Left, PlayerButton::Right)
        };
        let down_back = ButtonSet::EMPTY.with(PlayerButton::Down).with(away);
        let in_the_air = me.state_type() == StateType::Air;
        let being_hit = me.move_type() == MoveType::BeingHit;
        let guarding = is_common_guard_state(me.state_number());
        let free = !in_the_air && !being_hit && (me.has_control() || guarding);
        let gap_now = (other.position.x - me.position.x).abs();
        if fought {
            self.tally.fought += 1;
            if free {
                self.tally.free += 1;
                if gap_now < band.0 {
                    self.tally.below += 1;
                } else if gap_now > band.1 {
                    self.tally.above += 1;
                } else {
                    self.tally.in_band += 1;
                }
            }
        }
        // Its buttons going in come first.
        if let Doing::Entering {
            cue,
            picked,
            aim,
            feasible,
            since,
            came,
            from,
            throw,
        } = self.doing
        {
            let profile = &mine.moves()[picked.index as usize];
            if trace() && (cue.is_none() || throw) {
                eprintln!(
                    "KOTRACE entering tick {now} want {} state {} gap {gap_now:.0}",
                    profile.state,
                    me.state_number()
                );
            }
            // Out when its state is entered, or another attack state its buttons led to (a throw that connects at once
            // goes straight on to its throwing state).
            let led_to = me.move_type() == MoveType::Attack && me.state_number() != from;
            if (me.state_number() == profile.state || led_to) && !came {
                self.doing = Doing::Entering {
                    cue,
                    picked,
                    aim,
                    feasible,
                    since,
                    came: true,
                    from,
                    throw,
                };
                self.came_out(
                    cue,
                    profile.state,
                    me.state_number(),
                    aim,
                    feasible,
                    mine,
                    fought,
                    throw,
                );
            }
            let stepped = self.entry.step(me, mine, held);
            if trace() && throw {
                eprintln!(
                    "KOTRACE throw-buttons tick {now} {:?} other {} ctrl {}",
                    stepped,
                    other.state_number(),
                    me.has_control() as u8
                );
            }
            match stepped {
                Some(buttons) if now - since < PRESS_GIVE_UP => return (Some(buttons), false),
                _ => self.doing = Doing::Waiting,
            }
        }
        let seen = self.late(0);
        let before = self.late(1);
        let mut began = false;
        // The cues, on the late sight.
        if let (Some(seen), Some(before)) = (seen, before) {
            let seen_tick = now - self.delay as u32;
            let gap = (seen.body.x - me.position.x).abs();
            let busy = !matches!(
                self.doing,
                Doing::Waiting | Doing::Drawing { .. } | Doing::FeintIn { .. }
            );
            let can_start = free && !busy && me.has_control();
            let mut cue_met: Option<(Cue, u32, bool)> = None;
            // (d) Getting up: seen lying down within its band, the sweep is timed to be active on the first tick out of
            // the getting-up state, forecast from the lying time as the fight counts it as it lies down and the
            // getting-up animation's length; it walks into reach meanwhile, and the aim is put right when the getting
            // up is seen begin.
            // With `follow`, any sight of it lying answers the rise, wherever it lies (it walks
            // in meanwhile and gives up at the press when out of reach); a rise throw and a delayed rise aim later.
            let rise_seen = if setting.follow {
                seen.body.state == LYING && !self.rise_answered && their_getup > 0
            } else {
                seen.body.state == LYING
                    && before.body.state != LYING
                    && !self.rise_answered
                    && their_getup > 0
                    && gap <= band.1 + their_front
            };
            let rise_after = if setting.rise_throw {
                setting.throw_at
            } else {
                setting.getup_at
            } as i32
                + setting.rise_delay as i32;
            let rise_lead = if setting.rise_throw { throw_lead } else { lead };
            if rise_seen {
                self.rise_answered = true;
                let up_at = seen_tick + seen.recover.max(0) as u32 + their_getup as u32;
                let aim = (up_at as i32 + rise_after).max(0) as u32;
                self.up_forecast = Some(up_at);
                cue_met = Some((Cue::Rise, aim, aim as i32 >= now as i32 + rise_lead));
            }
            if seen.body.state == GETTING_UP && before.body.state != GETTING_UP && their_getup > 0 {
                if let Doing::Due {
                    cue: Cue::Rise,
                    picked,
                    throw,
                    ..
                } = self.doing
                {
                    let aim = (seen_tick as i32 + their_getup + rise_after + setting.sweep_delay as i32).max(0) as u32;
                    let profile = &mine.moves()[picked.index as usize];
                    let quiet = held.quiet_needed(mine, profile) as i32;
                    let picked_lead = lead_of(mine, picked);
                    let begin_at = (aim as i32 - picked_lead - quiet).max(now as i32) as u32;
                    let up_at = seen_tick + their_getup as u32;
                    if self.up_forecast.is_some() {
                        self.up_forecast = Some(up_at);
                    }
                    self.doing = Doing::Due {
                        cue: Cue::Rise,
                        picked,
                        begin_at,
                        aim,
                        feasible: aim as i32 >= now as i32 + picked_lead,
                        throw,
                        up_at,
                    };
                    if fought {
                        self.tally.rise_reaimed += 1;
                    }
                }
            }
            if seen.body.state != GETTING_UP && !(seen.body.hit || seen.body.state_type_lying()) {
                self.rise_answered = false;
            }
            // The seen ticks of its touchdowns and getting-up ends, for the quiet rule.
            if before.body.air && !seen.body.air {
                self.seen_landed = Some(seen_tick);
            }
            if before.body.state == GETTING_UP && seen.body.state != GETTING_UP {
                self.seen_rose = Some(seen_tick);
            }
            // (c) Coming down from a jump, landing within reach.
            if seen.body.air && !seen.body.hit {
                if !self.flight_answered {
                    self.flight_answered = true;
                    if let Some((ahead, x)) = landing_of(&seen.body, their_fall) {
                        if (x - me.position.x).abs() <= reach {
                            let aim = seen_tick + ahead + setting.land_at.max(0) as u32;
                            cue_met = cue_met.or(Some((Cue::Landing, aim, aim as i32 >= now as i32 + lead)));
                        }
                    }
                }
            } else {
                self.flight_answered = false;
            }
            // (b) In the recovery of an attack that touched nothing, within reach.
            if seen.body.attack && !seen.body.air && !seen.body.hit {
                let began_at = seen_tick.saturating_sub(seen.time.max(0) as u32);
                if let Some(attack) = theirs.attack_in_state(seen.body.state) {
                    let recovering = seen.time >= attack.startup + attack.active;
                    if trace() {
                        eprintln!(
                            "KOTRACE whiff? tick {now} state {} time {} startup {} active {} duration {} touched {} gap {gap:.0} reach {reach:.0}",
                            seen.body.state, seen.time, attack.startup, attack.active, attack.duration, seen.touched as u8
                        );
                    }
                    if recovering && !seen.touched && gap <= reach && self.whiff_answered != Some(began_at) {
                        self.whiff_answered = Some(began_at);
                        let left = attack.duration - seen.time - self.delay as i32;
                        cue_met = cue_met.or(Some((Cue::Whiff, now, left >= lead + LEAST_QUIET_TICKS as i32)));
                    }
                }
            }
            // (a) Coming in on the ground into its reach plus a step.
            let coming = (seen.body.x - me.position.x).signum() * -seen.body.velocity_x;
            let step = match setting.step {
                Some(step) => step as f64 * unit,
                None => their_walk.max(COMING_IN_SPEED) * (self.delay as i32 + lead + LEAST_QUIET_TICKS as i32) as f64,
            };
            let grounded_free = !seen.body.air && !seen.body.attack && !seen.body.hit;
            if gap > reach + step {
                self.arrival_armed = true;
            }
            if grounded_free && coming >= COMING_IN_SPEED && gap <= reach + step && self.arrival_armed {
                self.arrival_armed = false;
                let ticks_to_reach = ((gap - reach) / coming).max(0.0);
                let aim = seen_tick + ticks_to_reach.round() as u32;
                cue_met = cue_met.or(Some((
                    Cue::Arrival,
                    aim,
                    gap > reach && aim as i32 >= now as i32 + lead,
                )));
            }
            if let Some((cue, aim, feasible)) = cue_met {
                // While it doesn't punish, the landing and rise cues are withheld, and no sweep
                // is begun on a sight just after a touchdown or a getting-up end; a rise throw is counted apart.
                let after_quietly = |at: Option<u32>| at.is_some_and(|at| seen_tick.saturating_sub(at) <= QUIET_AFTER);
                let quiet_now = setting.cue_switch != CueSwitch::None
                    && !punishing
                    && matches!(cue, Cue::Arrival | Cue::Whiff)
                    && (after_quietly(self.seen_landed) || after_quietly(self.seen_rose));
                let on = setting.sweeps_on_now(cue, punishing) && !quiet_now;
                if fought && setting.sweeps_on(cue) && !setting.sweeps_on_now(cue, punishing) {
                    self.tally2.withheld += 1;
                }
                if fought && quiet_now && setting.sweeps_on_now(cue, punishing) {
                    self.tally2.quiet_skips += 1;
                }
                let rise_throw = cue == Cue::Rise && setting.rise_throw;
                let picked = if rise_throw { self.picks.throw } else { Some(sweep) };
                if fought && on && !rise_throw {
                    let counts = &mut self.tally.cues[cue.index()];
                    counts.met += 1;
                    counts.free += can_start as u32;
                }
                if can_start && on {
                    match picked {
                        Some(picked) => {
                            let aim = aim + setting.sweep_delay as u32;
                            let profile = &mine.moves()[picked.index as usize];
                            let quiet = held.quiet_needed(mine, profile) as i32;
                            let picked_lead = if rise_throw { throw_lead } else { lead };
                            let begin_at = (aim as i32 - picked_lead - quiet).max(now as i32) as u32;
                            if fought {
                                if rise_throw {
                                    self.tally2.throws_due += 1;
                                } else {
                                    let counts = &mut self.tally.cues[cue.index()];
                                    counts.attempted += 1;
                                    counts.feasible += feasible as u32;
                                }
                            }
                            let up_at = if cue == Cue::Rise {
                                self.up_forecast.unwrap_or(0)
                            } else {
                                0
                            };
                            if trace() && rise_throw {
                                eprintln!("KOTRACE rt-cue tick {now} seen {seen_tick} aim {aim} begin {begin_at} gap {gap:.1} free {} doing-was-waiting", can_start as u8);
                            }
                            self.doing = Doing::Due {
                                cue,
                                picked,
                                begin_at,
                                aim,
                                feasible,
                                throw: rise_throw,
                                up_at,
                            };
                            began = true;
                        }
                        None => {
                            if fought {
                                self.tally2.throws_due += 1;
                                self.tally2.throws_unavailable += 1;
                            }
                        }
                    }
                }
            }
            // The throw against a crouching guard held in reach.
            let crouched = seen.body.crouch && !seen.body.attack && !seen.body.hit;
            self.crouched_in_reach = if crouched && gap <= reach {
                self.crouched_in_reach.saturating_add(1)
            } else {
                0
            };
            if setting.throw
                && can_start
                && self.crouched_in_reach >= setting.throw_after
                && matches!(self.doing, Doing::Waiting)
            {
                self.crouched_in_reach = 0;
                if let Some(throw) = self.picks.throw {
                    if fought {
                        self.tally.throws_due += 1;
                    }
                    self.doing = Doing::Approaching {
                        picked: throw,
                        high: false,
                        since: now,
                    };
                    began = true;
                }
            }
            // The feint, every `feint` ticks (since the last one began, or the round did) when free and waiting.
            if setting.feint > 0
                && can_start
                && matches!(self.doing, Doing::Waiting)
                && now >= self.last_feint + setting.feint as u32
            {
                self.last_feint = now;
                if fought {
                    self.tally.feints += 1;
                }
                self.doing = Doing::FeintIn { since: now };
            }
            // Drawing it in: a step back every so often without contact.
            if setting.draw_every > 0
                && !setting.still
                && can_start
                && matches!(self.doing, Doing::Waiting)
                && self.quiet_ticks > 0
                && self.quiet_ticks.is_multiple_of(setting.draw_every as u32)
            {
                if fought {
                    self.tally.draws += 1;
                }
                self.doing = Doing::Drawing {
                    ticks_left: setting.draw_ticks,
                };
            }
        }
        // A rise throw whose moment passed while it couldn't press (hit, guarding or in the
        // air) is given up: it was beaten to it.
        if let Doing::Due {
            throw: true, begin_at, ..
        } = self.doing
        {
            if !free && now > begin_at {
                if fought {
                    self.tally2.throws_beaten += 1;
                }
                self.doing = Doing::Waiting;
            }
        }
        if !free {
            // Hit, guarding or in the air: down and back, to guard what comes as it lands or recovers.
            return (Some(down_back), began);
        }
        match self.doing {
            Doing::Due {
                cue,
                picked,
                begin_at,
                aim,
                feasible,
                throw,
                up_at: _,
            } => {
                // A rise throw is walked in to and pressed from as near as its triggers ask;
                // standing still, it never walks.
                let within = if throw {
                    within_of(mine, picked, my_front, their_front)
                } else {
                    reach
                };
                let target = if throw { within } else { reach - FEINT_INSIDE * unit };
                let rise_walk = cue == Cue::Rise && !setting.still && gap_now > target;
                if trace() && throw {
                    eprintln!(
                        "KOTRACE rt-due tick {now} begin {begin_at} gap {gap_now:.1} walk {} state {} ctrl {}",
                        rise_walk as u8,
                        me.state_number(),
                        me.has_control() as u8
                    );
                }
                if now >= begin_at {
                    if !me.has_control() {
                        return (Some(down_back), began);
                    }
                    // A landing or rise sweep due from before the switch isn't pressed once it
                    // doesn't punish.
                    if !setting.sweeps_on_now(cue, punishing) {
                        if fought {
                            self.tally2.withheld += 1;
                        }
                        self.doing = Doing::Waiting;
                        return (Some(down_back), began);
                    }
                    if trace() && throw {
                        eprintln!("KOTRACE rise-throw tick {now} gap {gap_now:.1} within {within:.1} my_front {my_front:.1} their_front {their_front:.1}");
                    }
                    if cue == Cue::Rise && gap_now > within {
                        // Not in reach when it rises: given up.
                        if fought {
                            if throw {
                                self.tally2.throws_unavailable += 1;
                            } else {
                                self.tally.cues[cue.index()].unavailable += 1;
                            }
                        }
                        self.doing = Doing::Waiting;
                        return (Some(down_back), began);
                    }
                    self.entry.start(picked.index);
                    if throw && fought {
                        self.tally2.throws_pressed += 1;
                    }
                    self.doing = Doing::Entering {
                        cue: Some(cue),
                        picked,
                        aim,
                        feasible,
                        since: now,
                        came: false,
                        from: me.state_number(),
                        throw,
                    };
                    if let Some(buttons) = self.entry.step(me, mine, held) {
                        return (Some(buttons), began);
                    }
                    self.doing = Doing::Waiting;
                } else if rise_walk {
                    if fought {
                        self.tally.approach_ticks += 1;
                    }
                    return (Some(ButtonSet::EMPTY.with(toward)), began);
                }
                // In reach for its rise throw, it stands (holding nothing) so that the throw's
                // buttons go in from standing, as they do after the throw variant's walk in.
                if throw {
                    return (Some(ButtonSet::EMPTY), began);
                }
                return (Some(down_back), began);
            }
            Doing::Approaching { picked, high: _, since } => {
                // A throw from as near as its triggers ask (front to front), a strike from its reach.
                let profile = &mine.moves()[picked.index as usize];
                let is_throw = mine
                    .attack_of(profile)
                    .is_some_and(|attack| attack.kind == AttackKind::Throw);
                let body_within = mine.ways_of(profile).iter().filter_map(|way| way.body_within()).min();
                let within = if is_throw {
                    my_front + body_within.unwrap_or(0) as f64 + their_front - THROW_SPARE
                } else {
                    picked.reach as f64 + their_front
                };
                if trace() {
                    eprintln!(
                        "KOTRACE approach tick {now} gap {gap_now:.0} within {within:.0} state {} ctrl {} their_state {}",
                        me.state_number(),
                        me.has_control() as u8,
                        other.state_number()
                    );
                }
                if now - since > PRESS_GIVE_UP * 3 {
                    self.doing = Doing::Waiting;
                } else if gap_now <= within && me.has_control() {
                    self.entry.start(picked.index);
                    self.doing = Doing::Entering {
                        cue: None,
                        picked,
                        aim: now,
                        feasible: true,
                        since: now,
                        came: false,
                        from: me.state_number(),
                        throw: false,
                    };
                    if let Some(buttons) = self.entry.step(me, mine, held) {
                        return (Some(buttons), began);
                    }
                    self.doing = Doing::Waiting;
                } else {
                    if fought {
                        self.tally.approach_ticks += 1;
                    }
                    return (Some(ButtonSet::EMPTY.with(toward)), began);
                }
            }
            Doing::FeintIn { since } => {
                let inside = reach - FEINT_INSIDE * unit;
                if gap_now <= inside || now - since > PRESS_GIVE_UP * 3 {
                    if fought {
                        self.tally.feint_ends += 1;
                    }
                    self.doing = Doing::Waiting;
                    let ending = match setting.feint_end {
                        FeintEnd::Retreat => None,
                        FeintEnd::Throw => self.picks.throw.map(|throw| (throw, false)),
                        FeintEnd::High => {
                            if fought {
                                self.tally.highs_due += 1;
                                self.tally.highs_unavailable += self.picks.high.is_none() as u32;
                            }
                            self.picks.high.map(|high| (high, true))
                        }
                    };
                    if let Some((picked, high)) = ending {
                        if fought && !high {
                            self.tally.throws_due += 1;
                        }
                        self.doing = Doing::Approaching {
                            picked,
                            high,
                            since: now,
                        };
                        return (Some(ButtonSet::EMPTY.with(toward)), true);
                    }
                    // Out again: back to the band.
                } else {
                    if fought {
                        self.tally.approach_ticks += 1;
                    }
                    return (Some(ButtonSet::EMPTY.with(toward)), began);
                }
            }
            Doing::Drawing { ticks_left } => {
                if ticks_left == 0 {
                    self.doing = Doing::Waiting;
                } else {
                    self.doing = Doing::Drawing {
                        ticks_left: ticks_left - 1,
                    };
                    if fought {
                        self.tally.retreat_ticks += 1;
                    }
                    return (Some(ButtonSet::EMPTY.with(away)), began);
                }
            }
            Doing::Entering { .. } | Doing::Waiting => {}
        }
        // Standing still, it only waits.
        if setting.still {
            return (Some(down_back), began);
        }
        // Waiting: crouching with down and back held, which guards whatever comes; walking back when the gap closes
        // below the band with no attack seen, until in band (cornered: it stays); walking in when far beyond it.
        let attack_seen = seen.is_some_and(|seen| seen.body.attack);
        let seen_gap = seen.map_or(gap_now, |seen| (seen.body.x - me.position.x).abs());
        let cornered = self
            .stuck_at
            .is_some_and(|at| (me.position.x - at).abs() < OUT_OF_CORNER * unit);
        if !cornered {
            self.stuck_at = None;
        }
        if seen_gap < band.0 && !attack_seen && !cornered {
            // Stuck against an edge: cornered.
            let moved = (me.position.x - self.last_x).abs();
            self.stuck_ticks = if moved < STUCK_PER_TICK {
                self.stuck_ticks.saturating_add(1)
            } else {
                0
            };
            self.last_x = me.position.x;
            if self.stuck_ticks >= CORNERED_AFTER {
                self.stuck_at = Some(me.position.x);
                self.stuck_ticks = 0;
            } else {
                if fought {
                    self.tally.retreat_ticks += 1;
                }
                return (Some(ButtonSet::EMPTY.with(away)), began);
            }
        }
        self.last_x = me.position.x;
        if cornered && fought {
            self.tally.cornered += 1;
        }
        if seen_gap > band.1 && !attack_seen {
            if fought {
                self.tally.approach_ticks += 1;
            }
            return (Some(ButtonSet::EMPTY.with(toward)), began);
        }
        (Some(down_back), began)
    }

    /// A move of its own came out: follow what comes of it.
    #[allow(clippy::too_many_arguments)]
    fn came_out(
        &mut self,
        cue: Option<Cue>,
        picked_state: i32,
        state: i32,
        aim: u32,
        feasible: bool,
        mine: &MoveCatalog,
        fought: bool,
        rise_throw: bool,
    ) {
        // Which cue this sweep came out for, for the residual watch to read.
        let letter = if rise_throw {
            b't'
        } else {
            cue.map_or(b'-', |cue| cue.letter() as u8)
        };
        LAST_CUE.with(|cell| cell.set((state, letter, aim)));
        let attack = mine.attack_in_state(picked_state).copied();
        let throw = attack.is_some_and(|attack| attack.kind == AttackKind::Throw);
        let high = attack.is_some_and(|attack| attack.must_be_guarded_high()) && cue.is_none();
        if fought && rise_throw {
            // A rise throw, counted apart.
            self.tally2.throws_out += 1;
            if let (Some(attack), Some(up_end)) = (attack, self.up_end) {
                self.tally2.throw_after_up_sum += self.ticks as i32 + attack.startup - up_end as i32;
                self.tally2.throw_after_up_n += 1;
            }
        } else if fought {
            match cue {
                Some(cue) => {
                    let counts = &mut self.tally.cues[cue.index()];
                    if feasible {
                        counts.out += 1;
                    } else {
                        counts.late_out += 1;
                    }
                    if let Some(attack) = attack {
                        counts.timing_error += self.ticks as i32 + attack.startup - aim as i32;
                        counts.timed += 1;
                    }
                }
                None if throw => self.tally.throws_out += 1,
                None if high => self.tally.highs_out += 1,
                None => {}
            }
        }
        self.followed = Some(Followed {
            cue,
            state,
            feasible,
            throw,
            high,
            ticks: 0,
            hit: false,
            guarded: false,
            rise_throw,
        });
        if !fought {
            self.followed = None;
        }
    }

    /// One fought tick of what came out.
    fn follow(&mut self, me: &Player, other: &Player) {
        let Some(mut followed) = self.followed else {
            return;
        };
        followed.ticks += 1;
        let was_hit = followed.hit;
        let by_me = other.get_hit.attacker_id == me.cells[cell::ID];
        if other.move_type() == MoveType::BeingHit && by_me {
            if GUARD_SHAKEN.contains(&other.state_number()) {
                followed.guarded = true;
            } else {
                followed.hit = true;
            }
        }
        followed.guarded |= me.cells[cell::MOVE_GUARDED] != 0 && me.state_number() == followed.state;
        followed.hit |= me.cells[cell::MOVE_HIT] != 0 && me.state_number() == followed.state;
        // A cue's sweep that hit, by what the computer was doing the tick before.
        if followed.hit && !was_hit {
            if let Some(cue) = followed.cue {
                self.tally.residual[cue.index()][self.computer_doing] += 1;
            }
        }
        let over =
            me.state_number() != followed.state || followed.ticks >= FOLLOW_TICKS || followed.hit || followed.guarded;
        if over {
            self.close(&followed);
            self.followed = None;
            // Pressure after a guarded sweep: a second attack at once.
            if followed.guarded
                && followed.cue.is_some_and(|cue| cue != Cue::Pressure)
                && self.pressure_wanted
                && followed.feasible
            {
                if let Some(next) = self.picks.quick_low.or(self.picks.quickest) {
                    self.tally.cues[Cue::Pressure.index()].met += 1;
                    self.tally.cues[Cue::Pressure.index()].free += 1;
                    self.tally.cues[Cue::Pressure.index()].attempted += 1;
                    self.tally.cues[Cue::Pressure.index()].feasible += 1;
                    self.doing = Doing::Due {
                        cue: Cue::Pressure,
                        picked: next,
                        begin_at: self.ticks,
                        aim: self.ticks,
                        feasible: true,
                        throw: false,
                        up_at: 0,
                    };
                }
            }
        } else {
            self.followed = Some(followed);
        }
    }

    /// What the computer (`other`, as it is) is doing on this tick, in DOINGS; the
    /// trackers of its own jumps and its getting up are kept here. Read by nothing that plays.
    fn computer_doing_now(&mut self, me: &Player, other: &Player) -> usize {
        let now = self.ticks;
        let being_hit = other.move_type() == MoveType::BeingHit;
        let state = other.state_number();
        if other.state_type() == StateType::Air && !being_hit {
            let toward = (me.position.x - other.position.x).signum() * other.velocity.x > 0.0;
            self.computer_air_at = Some((now, toward));
        }
        if state == GETTING_UP {
            self.computer_rose_at = Some(now);
        }
        if being_hit {
            self.computer_air_at = None;
        }
        if let Some((at, toward)) = self.computer_air_at.filter(|(at, _)| now <= at + LANDED_WITHIN) {
            let _ = at;
            return if toward { 0 } else { 1 };
        }
        if self.computer_rose_at.is_some_and(|at| now <= at + ROSE_WITHIN) {
            return 2;
        }
        if other.move_type() == MoveType::Attack {
            return 3;
        }
        if DASH_STATES.contains(&state) || state == WALKING || other.velocity.x.abs() >= WALKING_SPEED {
            return 4;
        }
        if is_common_guard_state(state) {
            return 5;
        }
        6
    }

    fn close(&mut self, followed: &Followed) {
        if followed.rise_throw {
            self.tally2.throws_captured += followed.hit as u32;
            return;
        }
        match followed.cue {
            Some(cue) => {
                let counts = &mut self.tally.cues[cue.index()];
                if followed.feasible {
                    if followed.hit {
                        counts.hit += 1;
                    } else if followed.guarded {
                        counts.guarded += 1;
                    } else {
                        counts.missed += 1;
                    }
                } else {
                    counts.late_hit += followed.hit as u32;
                }
            }
            None if followed.throw => self.tally.throws_hit += followed.hit as u32,
            None if followed.high => {
                self.tally.highs_hit += followed.hit as u32;
                self.tally.highs_guarded += followed.guarded as u32;
            }
            None => {}
        }
    }
}

/// Ticks from pressing `picked` to its first active tick.
fn lead_of(mine: &MoveCatalog, picked: PickedMove) -> i32 {
    let profile = &mine.moves()[picked.index as usize];
    profile.ticks_to_enter as i32 + mine.attack_of(profile).map_or(0, |attack| attack.startup)
}

/// The axis gap `picked` is pressed from: a throw's as near as its triggers ask (front to
/// front), a strike's reach.
fn within_of(mine: &MoveCatalog, picked: PickedMove, my_front: f64, their_front: f64) -> f64 {
    let profile = &mine.moves()[picked.index as usize];
    let is_throw = mine
        .attack_of(profile)
        .is_some_and(|attack| attack.kind == AttackKind::Throw);
    let body_within = mine.ways_of(profile).iter().filter_map(|way| way.body_within()).min();
    if is_throw {
        my_front + body_within.unwrap_or(0) as f64 + their_front - THROW_SPARE
    } else {
        picked.reach as f64 + their_front
    }
}

/// Every cue looked at is printed (`TRACE_KEEP_OUT`).
fn trace() -> bool {
    static ON: std::sync::OnceLock<bool> = std::sync::OnceLock::new();
    *ON.get_or_init(|| std::env::var_os("TRACE_KEEP_OUT").is_some())
}

/// When and where a body seen in the air comes down: in how many ticks after the tick seen, and at what axis.
fn landing_of(seen: &SeenBody, fall: f64) -> Option<(u32, f64)> {
    let fall = fall.max(SLOWEST_FALL);
    for ahead in 1..=FORECAST_MOST {
        let ticks = ahead as f64;
        let height = seen.height + seen.rising * ticks - fall * ticks * (ticks + 1.0) / 2.0;
        if height <= 0.0 {
            return Some((ahead, seen.x + seen.velocity_x * ticks));
        }
    }
    None
}

impl SeenBody {
    /// Lying on the floor, as anyone sees it.
    fn state_type_lying(&self) -> bool {
        self.state == LYING || self.state == GETTING_UP
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_keep_out_keys_read_back() {
        let mut setting = KeepOutSetting::default();
        for (key, value) in [
            ("band", "near"),
            ("cues", "ab"),
            ("sweep_delay", "12"),
            ("feint", "180"),
            ("feint_end", "high"),
            ("pressure", "1"),
            ("switch_at", "1600"),
        ] {
            assert_eq!(setting.read(key, value), Ok(true));
        }
        assert_eq!((setting.band_from, setting.band_to), NEAR_BAND);
        assert_eq!(setting.cues, 0b11);
        assert!(setting.text().contains(",cues=ab,") && setting.text().contains(",feint_end=high,"));
        assert_eq!(setting.read("lo", "3"), Ok(false));
        // The older settings' text is unchanged; the new keys are said once one is set.
        assert!(!KeepOutSetting::default().text().contains("follow"));
        assert_eq!(setting.read("cue_switch", "stop"), Ok(true));
        assert!(setting.text().contains(",cue_switch=stop,"));
        assert!(setting.read("cues", "x").is_err());
    }

    #[test]
    fn a_body_coming_down_lands_where_its_speed_carries_it() {
        let seen = SeenBody {
            x: 100.0,
            height: 10.0,
            velocity_x: -2.0,
            rising: 0.0,
            air: true,
            ..SeenBody::default()
        };
        let (ahead, x) = landing_of(&seen, 1.0).expect("it comes down");
        assert_eq!(ahead, 4);
        assert_eq!(x, 92.0);
    }
}
