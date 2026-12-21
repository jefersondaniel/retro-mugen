//! [`ApproachReadings`]: what one side of a match got out of coming at an opponent that keeps
//! away, read from the fight itself: how many of its attacks it began with the opponent within
//! their reach, how much of the fight it held back or guarded with the opponent's body too far
//! to hit it, what it lost while coming in, and what it lost in the second after the opponent
//! moved itself somewhere at once.
//!
//! These are the numbers whoever watches a match against a keep-away player looks at: a side
//! that guards across the screen, walks into what it was shown, or is struck right after the
//! opponent reappears, plays it badly whatever it wins.

use mugen_characters::MoveCatalog;
use mugen_expressions::MoveType;
use mugen_fight::{is_common_guard_state, FightData, Player};
use mugen_input::{ButtonSet, PlayerButton};

/// What life is counted in: thousandths of a bar.
const WHOLE_LIFE: i64 = 1000;
/// The width the distances below are written for, in game units: a game twice as wide has
/// them twice as long.
const WRITTEN_FOR_WIDTH: f64 = 640.0;
/// For how many ticks after it last moved toward its opponent a side is still coming in: about
/// a quarter of a second, the time a hit takes to land on someone who stepped into it.
const APPROACH_TICKS: u32 = 15;
/// The opponent moved itself somewhere at once when it went farther than this in one tick
/// without being hit, in written units: farther than any run or dash goes in a tick.
const RELOCATION_STEP: f64 = 32.0;
/// What a side loses for this long after a relocation is counted against it: a second.
const AFTER_A_RELOCATION_TICKS: u32 = 60;

/// The readings of one side, in one match or in many added up.
#[derive(Clone, Copy, Default, Debug)]
pub struct ApproachReadings {
    pub fought_ticks: u32,
    /// Attacks it began, and those it began with the opponent's body within the attack's
    /// reach as its catalog has it.
    pub attacks: u32,
    pub attacks_within_reach: u32,
    /// Fought ticks it held back or guarded while the opponent's body was farther from it
    /// than any strike of the opponent's catalog reaches.
    pub far_guard_ticks: u32,
    /// The life it lost while coming in, and in the second after a relocation, in thousandths
    /// of its bar; and how many relocations there were.
    pub lost_approaching: u32,
    pub lost_after_relocations: u32,
    pub relocations: u32,
    pub lost: u32,
}

impl ApproachReadings {
    pub fn add(&mut self, other: &ApproachReadings) {
        self.fought_ticks += other.fought_ticks;
        self.attacks += other.attacks;
        self.attacks_within_reach += other.attacks_within_reach;
        self.far_guard_ticks += other.far_guard_ticks;
        self.lost_approaching += other.lost_approaching;
        self.lost_after_relocations += other.lost_after_relocations;
        self.relocations += other.relocations;
        self.lost += other.lost;
    }

    /// The readings as a line, over `matches` matches.
    pub fn line(&self, matches: u32) -> String {
        let matches = matches.max(1);
        format!(
            "attack opportunities {} a match ({} of {} attacks begun within reach) | far guard {}.{}% of fought ticks | lost \
             approaching {} a match | lost within a second after a relocation {} a match ({} relocations a match) | lost \
             {} a match",
            self.attacks_within_reach / matches,
            self.attacks_within_reach,
            self.attacks,
            self.far_guard_ticks as u64 * 100 / self.fought_ticks.max(1) as u64,
            self.far_guard_ticks as u64 * 1000 / self.fought_ticks.max(1) as u64 % 10,
            self.lost_approaching / matches,
            self.lost_after_relocations / matches,
            self.relocations / matches,
            self.lost / matches,
        )
    }
}

/// Watches one side of a match for its [`ApproachReadings`].
#[derive(Default)]
pub struct ApproachWatch {
    readings: ApproachReadings,
    seen: bool,
    was_attacking: bool,
    last_state: i32,
    last_state_time: i32,
    last_life: i32,
    their_last_x: f64,
    /// The tick of the fight it last came toward its opponent on, and the last a relocation
    /// was seen on.
    approached_at: Option<u32>,
    relocated_at: Option<u32>,
}

impl ApproachWatch {
    /// One tick of `me` against `opponent`, holding `held`, is over on `tick`. `fought` is
    /// whether a round is being fought.
    pub fn watch(
        &mut self,
        data: &FightData,
        me: &Player,
        opponent: &Player,
        held: ButtonSet,
        tick: u32,
        fought: bool,
    ) {
        let unit = data.game_width as f64 / WRITTEN_FOR_WIDTH;
        let state = me.state_number();
        let state_time = me.time();
        if !fought || !self.seen {
            *self = Self {
                readings: self.readings,
                seen: true,
                last_state: state,
                last_state_time: state_time,
                last_life: me.life(),
                their_last_x: opponent.position.x,
                ..Self::default()
            };
            if !fought {
                return;
            }
        }
        let readings = &mut self.readings;
        readings.fought_ticks += 1;
        let mine = &data.characters.get(me.character).moves;
        let theirs = &data.characters.get(opponent.character).moves;
        let gap = (opponent.position.x - me.position.x).abs() - front_of(opponent, data);
        // An attack begun, as someone watching counts one: out of no attack, or a move of the
        // catalog gone into from another state or begun again.
        let attacking = me.move_type() == MoveType::Attack;
        let gone_into = state != self.last_state || state_time < self.last_state_time;
        let a_move = mine.moves().iter().any(|known| known.state == state);
        if attacking && (!self.was_attacking || gone_into && a_move) {
            readings.attacks += 1;
            let reach = mine
                .attack_in_state(state)
                .map(|attack| attack.farthest_front.max(attack.reach.front));
            readings.attacks_within_reach += reach.is_some_and(|reach| gap <= reach as f64) as u32;
        }
        let toward_is_right = opponent.position.x >= me.position.x;
        let (toward, away) = if toward_is_right {
            (PlayerButton::Right, PlayerButton::Left)
        } else {
            (PlayerButton::Left, PlayerButton::Right)
        };
        let holds_back = held.contains(away) && !held.contains(toward);
        let guards = is_common_guard_state(state);
        if (holds_back || guards) && gap > farthest_strike(theirs) {
            readings.far_guard_ticks += 1;
        }
        let coming_in = (opponent.position.x - me.position.x) * me.velocity.x > 0.0;
        if coming_in && me.move_type() != MoveType::BeingHit {
            self.approached_at = Some(tick);
        }
        let step = (opponent.position.x - self.their_last_x).abs();
        if step > RELOCATION_STEP * unit && opponent.move_type() != MoveType::BeingHit {
            if self.relocated_at.is_none_or(|at| tick > at + 1) {
                readings.relocations += 1;
            }
            self.relocated_at = Some(tick);
        }
        let life = me.life();
        if life < self.last_life {
            let lost = ((self.last_life - life) as i64 * WHOLE_LIFE / me.life_maximum().max(1) as i64) as u32;
            readings.lost += lost;
            if self.approached_at.is_some_and(|at| tick <= at + APPROACH_TICKS) {
                readings.lost_approaching += lost;
            }
            if self
                .relocated_at
                .is_some_and(|at| tick <= at + AFTER_A_RELOCATION_TICKS)
            {
                readings.lost_after_relocations += lost;
            }
        }
        self.was_attacking = attacking;
        self.last_state = state;
        self.last_state_time = state_time;
        self.last_life = life;
        self.their_last_x = opponent.position.x;
    }

    pub fn readings(&self) -> ApproachReadings {
        self.readings
    }
}

/// How far forward `player`'s body reaches from its axis, in game units.
fn front_of(player: &Player, data: &FightData) -> f64 {
    let scale = data.characters.get(player.character).local_scale_in(data.game_width);
    (player.size.ground_front as f32 * player.size.scale.x * scale.factor()) as f64
}

/// The farthest any attack of `catalog` that isn't fired reaches, in game units.
fn farthest_strike(catalog: &MoveCatalog) -> f64 {
    catalog
        .moves()
        .iter()
        .filter_map(|profile| catalog.attack_of(profile))
        .filter(|attack| attack.kind != mugen_characters::AttackKind::Projectile)
        .map(|attack| attack.farthest_front.max(attack.reach.front))
        .max()
        .unwrap_or(0) as f64
}
