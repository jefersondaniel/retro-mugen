//! [`LoopCensus`]: what became of each attack a loop player begins against someone, counted from
//! the fight alone, and what that someone was doing when one landed.
//!
//! Every attack the loop player begins is followed until it is over, and ends one way: it hit,
//! it was guarded standing, crouching or in the air, its player was hit first, or it missed,
//! because the other was in the air, on the floor, or out of its reach. A hit that lands is
//! told by what its target was doing on the tick before it (walking in, its own attack, a
//! guard of the wrong height, getting up) and by how long it had been free to act since it was
//! last hit, guarded a hit or got up.
//!
//! It reads both players' bodies, which only a harness may: none of it is in a game.

use std::collections::BTreeMap;

use mugen_expressions::{MoveType, StateType};
use mugen_fight::{is_common_guard_state, Player};

/// The states of the common files a player guards a hit in: standing, crouching, in the air.
const GUARD_HIT_STANDING: [i32; 2] = [150, 151];
const GUARD_HIT_CROUCHING: [i32; 2] = [152, 153];
const GUARD_HIT_AIR: [i32; 2] = [154, 155];
const CROUCHING_GUARD: i32 = 131;
/// The common files' states of being hit, falling, lying down, getting up and recovering.
const GET_HIT_STATES: std::ops::RangeInclusive<i32> = 5000..=5300;
/// The states of lying on the floor and getting up from it.
const ON_THE_FLOOR: [i32; 4] = [5100, 5101, 5110, 5120];
const GETTING_UP: i32 = 5120;
/// The common files' recoveries out of a fall, on the ground and in the air.
const RECOVERIES: std::ops::RangeInclusive<i32> = 5200..=5210;
/// The common files' walking, crouching and dashing states.
const STANDING: i32 = 0;
const STANDING_TO_CROUCHING: i32 = 10;
const CROUCHING: i32 = 11;
const CROUCHING_TO_STANDING: i32 = 12;
const WALKING: i32 = 20;
const DASHING_FORWARD: i32 = 100;
const DASHING_BACK: i32 = 105;
const BEFORE_A_JUMP: i32 = 40;
const LANDING: i32 = 52;
/// How soon after getting free a hit counts as landing on someone who has only just got free.
pub const JUST_FREE_TICKS: u32 = 20;

/// How an attack the loop player began ended.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug)]
pub enum AttackEnd {
    Hit,
    GuardedStanding,
    GuardedCrouching,
    GuardedInTheAir,
    /// Its player was hit before it touched.
    BeatenFirst,
    /// It missed someone in the air.
    MissedInTheAir,
    /// It missed someone lying down or getting up.
    MissedOnTheFloor,
    /// It missed someone on their feet: out of its reach.
    MissedOutOfReach,
}

/// What got its target free to act last, before a hit landed.
#[derive(Clone, Copy, PartialEq, Eq, PartialOrd, Ord, Debug, Default)]
pub enum FreedFrom {
    /// The round's start: never hit nor guarding before.
    #[default]
    Nothing,
    GettingUp,
    /// A recovery out of a fall, on the ground or in the air.
    Recovering,
    BeingHit,
    GuardingAHit,
}

/// A player's body on a tick, as the census compares one tick with the next.
#[derive(Clone, Copy, PartialEq, Debug)]
pub struct BodyOnTick {
    pub state: i32,
    pub time: i32,
    pub move_type: MoveType,
    pub state_type: StateType,
    pub x: f64,
    pub life: i32,
}

impl BodyOnTick {
    pub fn of(player: &Player) -> Self {
        Self {
            state: player.state_number(),
            time: player.time(),
            move_type: player.move_type(),
            state_type: player.state_type(),
            x: player.position.x,
            life: player.life(),
        }
    }

    fn guarding_a_hit(&self) -> bool {
        GUARD_HIT_STANDING
            .iter()
            .chain(&GUARD_HIT_CROUCHING)
            .chain(&GUARD_HIT_AIR)
            .any(|state| *state == self.state)
    }

    /// Being hit, guarding a hit, on the floor, getting up or recovering: not free to act.
    fn helpless(&self) -> bool {
        self.move_type == MoveType::BeingHit || self.guarding_a_hit() || GET_HIT_STATES.contains(&self.state)
    }

    /// Whether it is getting up off the floor, or lying there.
    pub fn is_down(&self) -> bool {
        self.on_the_floor() || self.state == GETTING_UP
    }

    pub fn is_helpless(&self) -> bool {
        self.helpless()
    }

    fn on_the_floor(&self) -> bool {
        ON_THE_FLOOR.contains(&self.state) || self.state_type == StateType::LyingDown
    }

    /// What it was doing, in plain words, for a hit that `low` or not landed on it.
    fn doing(&self, low: bool) -> String {
        if self.move_type == MoveType::Attack {
            return format!("its own attack ({})", self.state);
        }
        if self.state_type == StateType::Air || self.state == BEFORE_A_JUMP {
            return "jumping".to_string();
        }
        if is_common_guard_state(self.state) && !self.guarding_a_hit() {
            let crouching = self.state == CROUCHING_GUARD || self.state_type == StateType::Crouching;
            return match (crouching, low) {
                (false, true) => "guarding standing against a low".to_string(),
                (true, false) => "guarding crouching against a high".to_string(),
                _ => format!("starting or ending a guard ({})", self.state),
            };
        }
        match self.state {
            STANDING => "standing".to_string(),
            STANDING_TO_CROUCHING | CROUCHING | CROUCHING_TO_STANDING => "crouching".to_string(),
            WALKING => "walking".to_string(),
            DASHING_FORWARD => "dashing forward".to_string(),
            DASHING_BACK => "dashing back".to_string(),
            LANDING => "landing".to_string(),
            other => format!("state {other}"),
        }
    }
}

/// An attack of the loop player's under way.
#[derive(Clone, Copy, Debug)]
struct AttackUnderWay {
    state: i32,
    gap_at_start: i32,
    least_gap: i32,
    target_was_in_the_air: bool,
    target_was_on_the_floor: bool,
}

/// A hit that landed, and on what.
#[derive(Clone, Debug)]
pub struct Landed {
    pub tick: u32,
    pub attack_state: i32,
    pub doing: String,
    pub since_free: Option<u32>,
    pub freed_from: FreedFrom,
    pub gap: i32,
}

/// What became of every attack one player began against another, over one or more matches.
#[derive(Default)]
pub struct LoopCensus {
    /// Of each attack, by its state, how many ended each way.
    pub ends: BTreeMap<(i32, AttackEnd), u32>,
    pub landed: Vec<Landed>,
    /// Of the hits that landed: by what the target was doing.
    pub doing: BTreeMap<String, u32>,
    /// By what got the target free last and how long before.
    pub after_freed: BTreeMap<(FreedFrom, &'static str), u32>,
    /// Attacks begun so far, of the match under way and in all.
    pub begun_this_match: u32,
    pub begun: u32,
    under_way: Option<AttackUnderWay>,
    target_free_since: Option<u32>,
    target_freed_from: FreedFrom,
    target_was_helpless: bool,
}

/// The bucket of how long someone had been free when hit.
fn since_bucket(since: Option<u32>) -> &'static str {
    match since {
        None => "while helpless",
        Some(0..=5) => "0-5 ticks free",
        Some(6..=JUST_FREE_TICKS) => "6-20 ticks free",
        Some(21..=40) => "21-40 ticks free",
        Some(_) => "over 40 ticks free",
    }
}

impl LoopCensus {
    /// A new match starts: what was under way is let go.
    pub fn start_match(&mut self) {
        self.begun_this_match = 0;
        self.under_way = None;
        self.target_free_since = None;
        self.target_freed_from = FreedFrom::Nothing;
        self.target_was_helpless = false;
    }

    /// The tick just played, on which the loop player's body went from `attacker_before` to
    /// `attacker`, and its target's from `target_before` to `target`. `low_states` are the
    /// attacker's states that have to be guarded crouching. Says whether an attack began.
    pub fn watch(
        &mut self,
        tick: u32,
        attacker_before: &BodyOnTick,
        attacker: &BodyOnTick,
        target_before: &BodyOnTick,
        target: &BodyOnTick,
        low_states: &[i32],
    ) -> bool {
        let gap = (attacker.x - target.x).abs() as i32;
        // What freed the target last, and when, as it stood before this tick's hit.
        let (freed_from_before, free_since_before) = (self.target_freed_from, self.target_free_since);
        // The target's freedom: when it last stopped being helpless, and from what.
        let helpless = target.helpless();
        if self.target_was_helpless && !helpless {
            self.target_free_since = Some(tick);
        }
        if helpless {
            self.target_freed_from = if target.on_the_floor() || target.state == GETTING_UP {
                FreedFrom::GettingUp
            } else if RECOVERIES.contains(&target.state) {
                FreedFrom::Recovering
            } else if target.guarding_a_hit() {
                FreedFrom::GuardingAHit
            } else {
                FreedFrom::BeingHit
            };
        }
        self.target_was_helpless = helpless;
        let attacking = attacker.move_type == MoveType::Attack;
        let started = attacking
            && (attacker_before.move_type != MoveType::Attack
                || attacker_before.state != attacker.state
                || attacker.time < attacker_before.time);
        let ended = self.under_way.is_some() && (!attacking || started);
        if ended {
            let under_way = self.under_way.take().expect("an attack under way");
            let end = if under_way.target_was_in_the_air {
                AttackEnd::MissedInTheAir
            } else if under_way.target_was_on_the_floor {
                AttackEnd::MissedOnTheFloor
            } else {
                AttackEnd::MissedOutOfReach
            };
            *self.ends.entry((under_way.state, end)).or_default() += 1;
        }
        if started {
            self.begun += 1;
            self.begun_this_match += 1;
            self.under_way = Some(AttackUnderWay {
                state: attacker.state,
                gap_at_start: gap,
                least_gap: gap,
                target_was_in_the_air: false,
                target_was_on_the_floor: false,
            });
        }
        let Some(mut under_way) = self.under_way else {
            return started;
        };
        under_way.least_gap = under_way.least_gap.min(gap);
        under_way.target_was_in_the_air |= target.state_type == StateType::Air;
        under_way.target_was_on_the_floor |= target.on_the_floor();
        // A guarded hit is a state of being hit too, in the common files: it is told first.
        let guarded = target.guarding_a_hit() && !target_before.guarding_a_hit();
        let hit = !guarded
            && !target.guarding_a_hit()
            && target.move_type == MoveType::BeingHit
            && (target_before.move_type != MoveType::BeingHit || target_before.guarding_a_hit());
        let beaten = attacker.move_type == MoveType::BeingHit && attacker_before.move_type != MoveType::BeingHit;
        let end = if hit {
            Some(AttackEnd::Hit)
        } else if guarded {
            Some(if GUARD_HIT_CROUCHING.contains(&target.state) {
                AttackEnd::GuardedCrouching
            } else if GUARD_HIT_AIR.contains(&target.state) {
                AttackEnd::GuardedInTheAir
            } else {
                AttackEnd::GuardedStanding
            })
        } else if beaten {
            Some(AttackEnd::BeatenFirst)
        } else {
            None
        };
        match end {
            Some(end) => {
                *self.ends.entry((under_way.state, end)).or_default() += 1;
                self.under_way = None;
                if end == AttackEnd::Hit {
                    let since_free =
                        (!target_before.helpless()).then(|| free_since_before.map_or(tick, |since| tick - since));
                    let freed_from = if free_since_before.is_some() {
                        freed_from_before
                    } else {
                        FreedFrom::Nothing
                    };
                    let doing = target_before.doing(low_states.contains(&under_way.state));
                    *self.doing.entry(doing.clone()).or_default() += 1;
                    *self
                        .after_freed
                        .entry((freed_from, since_bucket(since_free)))
                        .or_default() += 1;
                    self.landed.push(Landed {
                        tick,
                        attack_state: under_way.state,
                        doing,
                        since_free,
                        freed_from,
                        gap: under_way.gap_at_start,
                    });
                }
            }
            None => self.under_way = Some(under_way),
        }
        started
    }

    /// The census as lines of text.
    pub fn lines(&self) -> Vec<String> {
        let mut lines = Vec::new();
        let mut by_state: BTreeMap<i32, u32> = BTreeMap::new();
        for ((state, _), count) in &self.ends {
            *by_state.entry(*state).or_default() += count;
        }
        for (state, total) in &by_state {
            let parts: Vec<String> = self
                .ends
                .iter()
                .filter(|((of, _), _)| of == state)
                .map(|((_, end), count)| format!("{end:?} {count}"))
                .collect();
            lines.push(format!("attack state {state}: {total} ended: {}", parts.join(", ")));
        }
        let landed = self.landed.len().max(1) as u32;
        lines.push(format!(
            "hits landed {}; what the one hit was doing on the tick before:",
            self.landed.len()
        ));
        let mut doing: Vec<(&String, &u32)> = self.doing.iter().collect();
        doing.sort_by_key(|(_, count)| std::cmp::Reverse(**count));
        for (what, count) in doing {
            lines.push(format!("    {count:>4} ({:>3}%) {what}", count * 100 / landed));
        }
        lines.push("by what last freed it and how long it had been free:".to_string());
        for ((from, since), count) in &self.after_freed {
            lines.push(format!(
                "    {count:>4} ({:>3}%) {from:?}, {since}",
                count * 100 / landed
            ));
        }
        lines
    }
}
