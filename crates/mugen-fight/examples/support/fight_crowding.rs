//! How crowded the scripted fight gets: how many entities the hit check places on a tick, and
//! how far apart along x they are. It reads the fight after each tick and decides nothing, so
//! it stays out of the checksum.

use mugen_animations::ElementBoxes;
use mugen_fight::{FightData, FightState, Player, Projectile};
use mugen_input::{ButtonSet, PlayerButton};

use crate::scripted_fight::{new_fight, FightScript, TICKS};

const WORST_PERCENT: usize = 99;
/// The same cache emptying as the benchmark's cold run.
const CACHE_POLLUTION_BYTES: usize = 1 << 20;
const CACHE_LINE_WORDS: usize = 16;
/// Ticks are grouped by how many entities the check placed: up to two, three, then more.
pub const PLACED_GROUPS: usize = 3;
const FEWEST_GROUPED: usize = 2;
/// How long each step of a motion is held.
const STEP_TICKS: u32 = 3;
/// How long a charge is held before its release.
const CHARGE_TICKS: u32 = 50;
/// How long a player waits after a motion, for its move to play out.
const WAIT_TICKS: u32 = 36;
/// Where the second player starts in the list, so the two don't mirror each other.
const SECOND_START: usize = 7;

const UP: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Up);
const DOWN: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Down);
const FORWARD: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Right);
const BACK: ButtonSet = ButtonSet::EMPTY.with(PlayerButton::Left);
const DOWN_FORWARD: ButtonSet = DOWN.union(FORWARD);
const DOWN_BACK: ButtonSet = DOWN.union(BACK);
/// Special moves' motions, for a player facing right; the last step is held with the button.
const MOTIONS: [&[ButtonSet]; 8] = [
    &[DOWN, DOWN_FORWARD, FORWARD],
    &[DOWN, DOWN_BACK, BACK],
    &[FORWARD, DOWN, DOWN_FORWARD],
    &[BACK, DOWN_BACK, DOWN, DOWN_FORWARD, FORWARD],
    &[FORWARD, DOWN_FORWARD, DOWN, DOWN_BACK, BACK],
    &[DOWN, DOWN_FORWARD, FORWARD, DOWN, DOWN_FORWARD, FORWARD],
    &[BACK, FORWARD],
    &[DOWN, UP],
];
/// Which motions start with a charge.
const CHARGED: [bool; 8] = [false, false, false, false, false, false, true, true];
const BUTTONS: [ButtonSet; 7] = [
    ButtonSet::EMPTY.with(PlayerButton::X),
    ButtonSet::EMPTY.with(PlayerButton::Y),
    ButtonSet::EMPTY.with(PlayerButton::Z),
    ButtonSet::EMPTY.with(PlayerButton::A),
    ButtonSet::EMPTY.with(PlayerButton::B),
    ButtonSet::EMPTY.with(PlayerButton::C),
    ButtonSet::EMPTY.with(PlayerButton::X).with(PlayerButton::Y),
];

/// A player that does nothing but special moves' motions, each with each button in turn, to
/// fire what projectiles its character has.
struct SpecialsScript {
    attempt: usize,
    step: usize,
    ticks_left: u32,
}

impl SpecialsScript {
    fn next(&mut self, facing_left: bool) -> ButtonSet {
        let motion = MOTIONS[self.attempt % MOTIONS.len()];
        let button = BUTTONS[(self.attempt / MOTIONS.len()) % BUTTONS.len()];
        if self.ticks_left == 0 {
            self.step += 1;
            if self.step > motion.len() {
                self.step = 0;
                self.attempt += 1;
            }
            let charged = CHARGED[self.attempt % MOTIONS.len()];
            self.ticks_left = match self.step {
                0 if charged => CHARGE_TICKS,
                step if step == motion.len() => WAIT_TICKS,
                _ => STEP_TICKS,
            };
        }
        self.ticks_left -= 1;
        let motion = MOTIONS[self.attempt % MOTIONS.len()];
        let held = match self.step {
            step if step + 1 == motion.len() => motion[step].union(button),
            step if step < motion.len() => motion[step],
            _ => ButtonSet::EMPTY,
        };
        held.relative_to_facing(facing_left)
    }
}

/// Which buttons a crowding run gives players.
#[derive(Clone, Copy)]
pub enum CrowdingScript {
    /// The benchmark's own fight.
    Benchmark,
    /// Nothing but special moves.
    Specials,
}
const PERCENT: usize = 100;

/// The most and the 99th percentile of one count over the fight's ticks.
pub struct Spread {
    pub median: f64,
    pub most: f64,
    pub worst_percent: f64,
}

fn spread_of(samples: &mut [f64]) -> Spread {
    samples.sort_by(|left, right| left.total_cmp(right));
    Spread {
        median: samples[samples.len() / 2],
        most: samples[samples.len() - 1],
        worst_percent: samples[samples.len() * WORST_PERCENT / PERCENT],
    }
}

/// Counts over the fight, each tick read after it ran.
pub struct Crowding {
    /// Players, helpers and projectiles.
    pub entities: Spread,
    /// What the check places to hit: players' attacks and projectiles that can hit.
    pub attacking: Spread,
    /// What the check places to be hit: players' and live projectiles' `Clsn2`.
    pub hittable: Spread,
    pub projectiles: Spread,
    pub explods: Spread,
    pub helpers: Spread,
    /// From the leftmost to the rightmost placed entity, in game units.
    pub width: Spread,
    /// The same, on ticks with a projectile placed.
    pub width_with_projectiles: Spread,
    pub ticks_with_projectiles: usize,
    /// What a tick cost cold, in microseconds, by how many entities were placed after it:
    /// up to two, three, and four or more. `None` where no tick had that many.
    pub cold_by_placed: [Option<(Spread, usize)>; PLACED_GROUPS],
}

fn player_boxes<'a>(data: FightData<'a>, player: &Player) -> &'a ElementBoxes {
    data.characters
        .get(player.animation_owner)
        .collision
        .element(player.boxes_from + player.animation.element() as u32)
}

fn projectile_boxes<'a>(data: FightData<'a>, projectile: &Projectile) -> &'a ElementBoxes {
    data.characters
        .get(projectile.animation_owner)
        .collision
        .element(projectile.boxes_from + projectile.animation.element() as u32)
}

fn held_by(
    which: CrowdingScript,
    state: &FightState,
    script: &mut FightScript,
    specials: &mut [SpecialsScript; 2],
) -> [ButtonSet; 2] {
    match which {
        CrowdingScript::Benchmark => script.next(),
        CrowdingScript::Specials => [0, 1].map(|side| specials[side].next(state.players[side].facing.is_left())),
    }
}

/// `now` answers nanoseconds, as for the benchmark.
pub fn fight_crowding(data: FightData, which: CrowdingScript, now: &dyn Fn() -> f64) -> Crowding {
    let mut pollution = vec![0u32; CACHE_POLLUTION_BYTES / std::mem::size_of::<u32>()];
    let mut costs: [Vec<f64>; PLACED_GROUPS] = Default::default();
    let mut state = new_fight(data);
    let mut script = FightScript::new();
    let mut specials = [0, SECOND_START].map(|attempt| SpecialsScript {
        attempt,
        step: 0,
        ticks_left: 0,
    });
    let mut entities = Vec::with_capacity(TICKS);
    let mut attacking = Vec::with_capacity(TICKS);
    let mut hittable = Vec::with_capacity(TICKS);
    let mut projectiles = Vec::with_capacity(TICKS);
    let mut explods = Vec::with_capacity(TICKS);
    let mut helpers = Vec::with_capacity(TICKS);
    let mut width = Vec::with_capacity(TICKS);
    let mut width_with_projectiles = Vec::new();
    for _ in 0..TICKS {
        let held = held_by(which, &state, &mut script, &mut specials);
        for at in (0..pollution.len()).step_by(CACHE_LINE_WORDS) {
            pollution[at] = pollution[at].wrapping_add(1);
        }
        let start = now();
        state.tick(&data, held);
        let cost = (now() - start) / 1000.0;
        let mut placed_players: usize = 0;
        let (mut attacks, mut hurts, mut fired) = (0, 0, 0);
        let mut placed_projectiles = 0;
        let (mut left, mut right) = (f64::MAX, f64::MIN);
        let mut place = |x: f64| {
            left = left.min(x);
            right = right.max(x);
        };
        let mut in_use = 0;
        for player in state.players.players_in_use() {
            in_use += 1;
            let boxes = player_boxes(data, player);
            let attacks_now = player.attack.active && player.attack.definition.is_some() && boxes.has_attack();
            attacks += usize::from(attacks_now);
            hurts += usize::from(boxes.has_hurt());
            if attacks_now || boxes.has_hurt() {
                placed_players += 1;
                place((player.position + player.draw_offset).x);
            }
            for projectile in &player.projectiles {
                fired += 1;
                let boxes = projectile_boxes(data, projectile);
                let attacks_now = projectile.can_hit() && boxes.has_attack();
                let body = projectile.is_live() && boxes.has_hurt();
                attacks += usize::from(attacks_now);
                hurts += usize::from(body);
                if attacks_now || body {
                    placed_projectiles += 1;
                    place(projectile.position.x);
                }
            }
        }
        let placed = placed_players + placed_projectiles;
        costs[placed.saturating_sub(FEWEST_GROUPED).min(PLACED_GROUPS - 1)].push(cost);
        entities.push((in_use + fired) as f64);
        helpers.push((in_use - mugen_fight::SIDE_COUNT) as f64);
        attacking.push(attacks as f64);
        hittable.push(hurts as f64);
        projectiles.push(fired as f64);
        explods.push(state.explods.len() as f64);
        let across = if right >= left { right - left } else { 0.0 };
        width.push(across);
        if placed_projectiles > 0 {
            width_with_projectiles.push(across);
        }
    }
    let ticks_with_projectiles = width_with_projectiles.len();
    if width_with_projectiles.is_empty() {
        width_with_projectiles.push(0.0);
    }
    Crowding {
        entities: spread_of(&mut entities),
        attacking: spread_of(&mut attacking),
        hittable: spread_of(&mut hittable),
        projectiles: spread_of(&mut projectiles),
        explods: spread_of(&mut explods),
        helpers: spread_of(&mut helpers),
        width: spread_of(&mut width),
        width_with_projectiles: spread_of(&mut width_with_projectiles),
        ticks_with_projectiles,
        cold_by_placed: costs.map(|mut group| {
            let count = group.len();
            (count > 0).then(|| (spread_of(&mut group), count))
        }),
    }
}
