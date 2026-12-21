//! The audit of what a computer player watched of its enemies' moves, against the truth.
//!
//! A computer player reads its enemies late and is told only what the screen shows. The
//! harness sees the fight itself: every tick of each enemy with no delay, whether it has
//! control, and who dealt each hit to the computer's player. It follows each enemy's moves
//! as the computer does, by the same names (the state and the action a move began with, and
//! for what flies its maker's move and its own action), and keeps what each really did:
//! when it showed what it hits with, where that reached and for how long, when its player was
//! free again and when control was back, what it took off the computer's player when it hit
//! and when it was guarded, and whether anything else hit that player meanwhile.
//!
//! At the end of a match each variant the computer kept is held against the real sightings
//! of its move that came out the same way (hit, guarded, or touching nothing), field by field,
//! within the tolerances the computer agrees sightings by; and each commitment it counted is
//! matched with an attack really begun, as late as its level reads. Nothing here is told to
//! the computer.

use mugen_ai::{
    thousandths_of, ComputerPlayer, ComputerSeats, Difficulty, Met, MoveKey, MoveSource, ProjectileReadings,
    WatchedMove, DAMAGE_AGREES, REACH_AGREES, SPEED_AGREES, TICKS_AGREE,
};
use mugen_characters::MoveCatalog;
use mugen_expressions::MoveType;
use mugen_fight::{FightData, FightState, Player};

/// How many ticks either way of where its level reads it a commitment may be counted and
/// still be the attack begun then: the computer counts a body's attack the tick it is read
/// in one, and what flies the tick it is read out.
const MATCH_WINDOW: i64 = 2;
/// A real sighting followed for longer than this many ticks without control coming back is
/// closed there: nothing a match plays lasts as long.
const LONGEST_FOLLOWED: u32 = 300;
/// How many of the worst misses are kept to be printed.
const WORST_KEPT: usize = 6;
/// What flies is matched with the computer's name for it by its own action and its maker's
/// move, and its speed is written as the computer's is: sixteenths of a unit a tick.
const MOTION_FRACTION: f64 = 16.0;

/// Where something reached, as the computer keeps it: in front of a body facing right, and
/// above and below where it stands.
#[derive(Clone, Copy, Default, Debug)]
struct Reach {
    forward: i32,
    top: i32,
    bottom: i32,
}

/// How a real sighting met the computer's player.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum Outcome {
    Hit,
    Guarded,
    Nothing,
}

/// One move of an enemy's body as the fight really played it.
#[derive(Clone, Copy, Debug)]
struct RealSighting {
    key: MoveKey,
    began: u32,
    area_first: Option<u32>,
    area_last: u32,
    reach: Reach,
    /// When its body was first in no attack, and when control was back after that.
    free_at: Option<u32>,
    control_at: Option<u32>,
    hit: i32,
    guarded: i32,
    did_hit: bool,
    did_guard: bool,
    /// Something else hit the computer's player while it was under way.
    other_hit: bool,
    /// Its enemy was hit or held out of it, or it went into another move, before it was free.
    cut_short: bool,
}

impl RealSighting {
    fn outcome(&self) -> Outcome {
        if self.did_hit {
            Outcome::Hit
        } else if self.did_guard {
            Outcome::Guarded
        } else {
            Outcome::Nothing
        }
    }
}

/// Something an enemy fired, as the fight really played it.
#[derive(Clone, Copy, Debug)]
struct RealFlight {
    key: MoveKey,
    place: u16,
    born: u32,
    last: u32,
    speed_forward: i32,
    speed_down: i32,
}

/// An attack or a firing an enemy really began.
#[derive(Clone, Copy, Debug)]
struct RealStart {
    tick: u32,
    key: MoveKey,
    counted: bool,
}

/// What an enemy's body was on the last tick.
#[derive(Clone, Copy)]
struct BodyThen {
    state: i32,
    time: i32,
    move_type: MoveType,
    in_own_states: bool,
}

/// What is followed of one enemy.
struct EnemyTruth {
    slot: usize,
    open: Option<RealSighting>,
    done: Vec<RealSighting>,
    flying: Vec<RealFlight>,
    flown: Vec<RealFlight>,
    starts: Vec<RealStart>,
    then: Option<BodyThen>,
    /// Which of its helpers were attacking on the last tick, by slot.
    helpers_attacking: Vec<usize>,
    /// How many commitments the computer's ring of it had put in by the last tick.
    counted_before: u32,
    /// The move of its whose hit landed on the computer's player on the last tick: what that
    /// hit took comes off the bar on this one.
    landed: Option<Landed>,
}

/// A hit that landed on the computer's player: the tick the move it is of began, and whether
/// it was guarded.
#[derive(Clone, Copy, Debug)]
struct Landed {
    began: u32,
    guarded: bool,
}

/// One field of a variant that was off the truth by more than its tolerance.
#[derive(Clone, Debug)]
pub struct Miss {
    pub key: MoveKey,
    pub field: &'static str,
    pub watched: i32,
    pub real: i32,
    pub tolerance: i32,
    pub cause: &'static str,
}

impl Miss {
    /// How far off it was, in tolerances.
    fn badness(&self) -> i64 {
        (self.watched - self.real).abs() as i64 * 100 / self.tolerance.max(1) as i64
    }
}

/// What the audit of some matches came to.
#[derive(Default)]
pub struct WatchedTally {
    pub matches: u32,
    pub entries: u32,
    pub timing_sightings: u32,
    pub sightings: u32,
    pub evictions: u32,
    pub unkept: u32,
    /// Fields compared and those within tolerance, by field.
    pub compared: [u32; FIELDS.len()],
    pub within: [u32; FIELDS.len()],
    /// Fields off the middle real sighting by more than the tolerance, and no further from the
    /// real sightings' least or most than it.
    pub within_the_real_range: [u32; FIELDS.len()],
    /// Variants with no real sighting of their name to compare with.
    pub without_truth: u32,
    /// Names of moves really seen that the computer kept no variant of.
    pub real_names_not_kept: u32,
    pub real_starts: u32,
    pub counted: u32,
    pub matched: u32,
    pub missed: u32,
    /// Of those missed: attacks of a body, things fired, helpers' attacks.
    pub missed_by_source: [u32; 3],
    pub counted_twice_or_unreal: u32,
    pub strikes_credited: u32,
    pub strikes_from_nothing_seen: u32,
    pub strikes_from_more_than_one: u32,
    /// Of what flies: shots shown to the computer while being removed, which can still hit,
    /// and the ticks they were; shots shown ending harmlessly; and ticks its sight held as
    /// many threats as it shows, where more may have been left out.
    pub removing_shots_shown: u32,
    pub removing_ticks_shown: u32,
    pub harmless_endings_shown: u32,
    pub ticks_full_of_threats: u32,
    pub worst: Vec<Miss>,
}

/// The fields compared, in the order of [`WatchedTally::compared`].
pub const FIELDS: [&str; 10] = [
    "startup", "forward", "top", "bottom", "active", "length", "hit", "guarded", "speed", "lifetime",
];

impl WatchedTally {
    pub fn add(&mut self, other: WatchedTally) {
        self.matches += other.matches;
        self.entries += other.entries;
        self.timing_sightings += other.timing_sightings;
        self.sightings += other.sightings;
        self.evictions += other.evictions;
        self.unkept += other.unkept;
        for field in 0..FIELDS.len() {
            self.compared[field] += other.compared[field];
            self.within[field] += other.within[field];
            self.within_the_real_range[field] += other.within_the_real_range[field];
        }
        self.without_truth += other.without_truth;
        self.real_names_not_kept += other.real_names_not_kept;
        self.real_starts += other.real_starts;
        self.counted += other.counted;
        self.matched += other.matched;
        self.missed += other.missed;
        for source in 0..self.missed_by_source.len() {
            self.missed_by_source[source] += other.missed_by_source[source];
        }
        self.counted_twice_or_unreal += other.counted_twice_or_unreal;
        self.strikes_credited += other.strikes_credited;
        self.strikes_from_nothing_seen += other.strikes_from_nothing_seen;
        self.strikes_from_more_than_one += other.strikes_from_more_than_one;
        self.removing_shots_shown += other.removing_shots_shown;
        self.removing_ticks_shown += other.removing_ticks_shown;
        self.harmless_endings_shown += other.harmless_endings_shown;
        self.ticks_full_of_threats += other.ticks_full_of_threats;
        self.worst.extend(other.worst);
        self.worst.sort_by_key(|miss| std::cmp::Reverse(miss.badness()));
        self.worst.truncate(WORST_KEPT);
    }

    pub fn print(&self, label: &str) {
        let compared: u32 = self.compared.iter().sum();
        let within: u32 = self.within.iter().sum();
        let in_range: u32 = self.within_the_real_range.iter().sum();
        let share = |part: u32, whole: u32| part as u64 * 100 / whole.max(1) as u64;
        println!(
            "{label}: matches {} | variants kept {} from {} sightings, {} with their timing whole | fields within \
             tolerance of the middle real sighting {within} of {compared} ({}%), off it within the real range {in_range}, \
             outside {} | let go {}, no room {} | variants with nothing real to hold against {}, real names never \
             kept {}",
            self.matches,
            self.entries,
            self.sightings,
            self.timing_sightings,
            share(within, compared),
            compared - within - in_range,
            self.evictions,
            self.unkept,
            self.without_truth,
            self.real_names_not_kept,
        );
        let by_field: Vec<String> = FIELDS
            .iter()
            .enumerate()
            .map(|(field, name)| {
                format!(
                    "{name} {}+{}/{}",
                    self.within[field], self.within_the_real_range[field], self.compared[field]
                )
            })
            .collect();
        println!(
            "    by field (within + in the real range / compared): {}",
            by_field.join(", ")
        );
        println!(
            "    commitments: really begun {}, counted {}, of those matched {}, missed {} (bodies {}, fired {}, helpers {}), counted \
             twice or of nothing begun {} | strikes read: put down to one thing {}, to nothing seen {}, to more than one {}",
            self.real_starts,
            self.counted,
            self.matched,
            self.missed,
            self.missed_by_source[0],
            self.missed_by_source[1],
            self.missed_by_source[2],
            self.counted_twice_or_unreal,
            self.strikes_credited,
            self.strikes_from_nothing_seen,
            self.strikes_from_more_than_one,
        );
        println!(
            "    shots ending: shown being removed {} (on {} ticks), shown ending harmlessly {} | ticks its sight was \
             full of threats {}",
            self.removing_shots_shown,
            self.removing_ticks_shown,
            self.harmless_endings_shown,
            self.ticks_full_of_threats,
        );
        for miss in &self.worst {
            println!(
                "    worst: {:?} state {} action {} {}: watched {} real {} (tolerance {}), {}",
                miss.key.source,
                miss.key.state,
                miss.key.action,
                miss.field,
                miss.watched,
                miss.real,
                miss.tolerance,
                miss.cause
            );
        }
    }
}

/// The audit of one computer player's watching through one match.
pub struct WatchedAudit {
    computer_slot: usize,
    delay: u32,
    enemies: Vec<EnemyTruth>,
    life_before: i32,
    counted: u32,
    matched: u32,
    counted_twice_or_unreal: u32,
    last_tick: u32,
    /// The shots shown being removed and ending harmlessly, by their player's slot, place and
    /// the tick they were fired on.
    removing_shown: Vec<(usize, u16, u32)>,
    endings_shown: Vec<(usize, u16, u32)>,
    removing_ticks_shown: u32,
    ticks_full_of_threats: u32,
    /// With `TRACE_WATCHED_STRIKES` set: what dealt each hit on the computer's player and what
    /// its sight showed on that tick, for the last ticks, printed for each hit it put down to
    /// nothing seen or to more than one thing once it reads it.
    trace: Option<StrikeTrace>,
    /// By slot, what the attack there had come to on the last tick: what tells whether it
    /// reached the computer's player on this one.
    attacks_before: Vec<AttackSeen>,
}

/// What a slot's attack had come to on a tick, as far as the computer's player goes.
#[derive(Clone, Copy, PartialEq, Eq, Default)]
struct AttackSeen {
    /// The `ID` of the player in the slot, which a helper taking the slot changes.
    id: i32,
    /// Which of its attacks it was.
    started: u32,
    /// Whether that attack had reached the computer's player.
    reached: bool,
}

/// What a trace of strikes keeps.
struct StrikeTrace {
    /// By tick, what was told of the hits on that tick.
    told: std::collections::VecDeque<(u32, String)>,
    from_nothing_seen: u32,
    from_more_than_one: u32,
}

/// How many ticks of hits a trace keeps: more than the latest any level reads.
const TICKS_TRACED: usize = 40;

/// Where `player`'s attack boxes are on the stage, when its picture has any around something.
fn attack_area(data: &FightData, player: &Player) -> Option<(i32, i32, i32, i32)> {
    let boxes = &data.characters.get(player.animation_owner).collision;
    let element = boxes.element(player.boxes_from + player.animation.element() as u32);
    if !element.has_attack() {
        return None;
    }
    let origin = player.position + player.draw_offset;
    let bounds = element.attack_bounds;
    let (near, far) = if player.facing.is_left() {
        (-bounds.bottom_right.x, -bounds.top_left.x)
    } else {
        (bounds.top_left.x, bounds.bottom_right.x)
    };
    let at = |from: f64, offset: i32| (from + offset as f64) as i32;
    let (left, right) = (at(origin.x, near), at(origin.x, far));
    // A box of no width is around nothing, as the sight takes it.
    (left < right).then(|| {
        (
            left,
            at(origin.y, bounds.top_left.y),
            right,
            at(origin.y, bounds.bottom_right.y),
        )
    })
}

/// Whether `player` is going into an attack, `then` being it on the tick before: the rule the
/// computer follows, here on the fight itself.
fn begins(then: Option<BodyThen>, player: &Player, catalog: &MoveCatalog) -> bool {
    let own = player.state_owner == player.character;
    if !own || player.move_type() != MoveType::Attack {
        return false;
    }
    let Some(then) = then else {
        return player.time() == 0;
    };
    if then.move_type != MoveType::Attack || !then.in_own_states {
        return true;
    }
    if then.state == player.state_number() {
        return player.time() < then.time;
    }
    catalog
        .moves()
        .iter()
        .any(|profile| profile.state == player.state_number())
}

/// What the real sightings of a move came to in one field: the middle one, and the least and
/// the most.
#[derive(Clone, Copy)]
struct Real {
    middle: i32,
    least: i32,
    most: i32,
}

/// The middle of `values`, with their least and most.
fn median(mut values: Vec<i32>) -> Option<Real> {
    if values.is_empty() {
        return None;
    }
    values.sort_unstable();
    Some(Real {
        middle: values[values.len() / 2],
        least: values[0],
        most: values[values.len() - 1],
    })
}

/// The one of `values` nearest `watched`, with their least and most: where what a field
/// comes to differs from one real sighting to the next, as damage does.
fn nearest(watched: i32, values: Vec<i32>) -> Option<Real> {
    let middle = *values.iter().min_by_key(|real| (*real - watched).abs())?;
    median(values).map(|real| Real { middle, ..real })
}

impl WatchedAudit {
    /// An audit of the computer player of `computer_slot`, at `level`, against each root
    /// player of the other side.
    pub fn new(state: &FightState, computer_slot: usize, level: i32) -> Self {
        let roots = state.players.roots();
        let side = roots[computer_slot].side;
        let enemies = (0..roots.len())
            .filter(|slot| roots[*slot].side != side)
            .map(|slot| EnemyTruth {
                slot,
                open: None,
                done: Vec::new(),
                flying: Vec::new(),
                flown: Vec::new(),
                starts: Vec::new(),
                then: None,
                helpers_attacking: Vec::new(),
                counted_before: 0,
                landed: None,
            })
            .collect();
        Self {
            computer_slot,
            delay: Difficulty::of_level(level).observation_delay as u32,
            enemies,
            life_before: roots[computer_slot].life(),
            counted: 0,
            matched: 0,
            counted_twice_or_unreal: 0,
            last_tick: 0,
            removing_shown: Vec::new(),
            endings_shown: Vec::new(),
            removing_ticks_shown: 0,
            ticks_full_of_threats: 0,
            trace: std::env::var_os("TRACE_WATCHED_STRIKES").map(|_| StrikeTrace {
                told: std::collections::VecDeque::new(),
                from_nothing_seen: 0,
                from_more_than_one: 0,
            }),
            attacks_before: Vec::new(),
        }
    }

    /// Takes in the tick the fight just played.
    pub fn watch(&mut self, state: &FightState, computers: &ComputerSeats, data: &FightData) {
        let tick = state.tick;
        self.last_tick = tick;
        let roots = state.players.roots();
        let me = &roots[self.computer_slot];
        // The computer watches while it acts: the round is fought and its player stands, or is
        // the last of its side, whose round is about to be called.
        let partner_stands = (0..roots.len())
            .any(|slot| slot != self.computer_slot && roots[slot].side == me.side && roots[slot].life() > 0);
        let fought = state.is_fought() && (me.life() > 0 || !partner_stands);
        let lost = thousandths_of((self.life_before - me.life()).max(0), me.life_maximum());
        self.life_before = me.life();
        // An attack reaches a player once, from the tick its controller fired: one that has
        // reached the computer's player now and hadn't on the last tick, or is another attack
        // than the last tick's, reached it on this one.
        let me_id = me.id();
        let reach = state.players.reach();
        self.attacks_before
            .resize(reach.max(self.attacks_before.len()), AttackSeen::default());
        let mut reached_by: Vec<usize> = Vec::new();
        for (slot, before) in self.attacks_before.iter_mut().enumerate().take(reach) {
            let player = &state.players[slot];
            let now = AttackSeen {
                id: player.id(),
                started: player.attack.started,
                reached: player.in_use && player.attack.has_reached(me_id),
            };
            let again = before.id == now.id && before.started == now.started && before.reached;
            if now.reached && !again {
                reached_by.push(slot);
            }
            *before = now;
        }
        // What a hit takes comes off the bar on the tick after the one it lands on: what was
        // lost now is what the hits that landed on the last tick took. Life lost after no hit
        // that reached it is of something that flies.
        let flown_into = lost > 0 && self.enemies.iter().all(|enemy| enemy.landed.is_none());
        let guarded = me.get_hit.guarded;
        for enemy in &mut self.enemies {
            if let Some(landed) = enemy.landed.take() {
                let of_it = |sighting: &&mut RealSighting| sighting.began == landed.began;
                let sighting = enemy
                    .open
                    .as_mut()
                    .filter(of_it)
                    .or(enemy.done.last_mut().filter(of_it));
                if let Some(sighting) = sighting {
                    if landed.guarded {
                        sighting.guarded += lost;
                    } else {
                        sighting.hit += lost;
                    }
                }
            }
        }
        for enemy in &mut self.enemies {
            let player = &roots[enemy.slot];
            let catalog = &data.characters.get(player.character).moves;
            let by_it = reached_by.contains(&enemy.slot);
            let by_another = flown_into || reached_by.iter().any(|slot| *slot != enemy.slot);
            if let Some(open) = &mut enemy.open {
                if by_it {
                    if guarded {
                        open.did_guard = true;
                    } else {
                        open.did_hit = true;
                    }
                    enemy.landed = Some(Landed {
                        began: open.began,
                        guarded,
                    });
                }
                open.other_hit |= by_another;
            }
            if !fought {
                if let Some(mut open) = enemy.open.take() {
                    open.cut_short = open.free_at.is_none();
                    enemy.done.push(open);
                }
                enemy.then = None;
                enemy.flying.clear();
                enemy.helpers_attacking.clear();
                continue;
            }
            let held = player.move_type() == MoveType::BeingHit || player.state_owner != player.character;
            if begins(enemy.then, player, catalog) {
                if let Some(mut open) = enemy.open.take() {
                    open.cut_short |= open.free_at.is_none();
                    enemy.done.push(open);
                }
                let key = MoveKey::of_body(player.state_number(), player.animation_number());
                enemy.starts.push(RealStart {
                    tick,
                    key,
                    counted: false,
                });
                enemy.open = Some(RealSighting {
                    key,
                    began: tick,
                    area_first: None,
                    area_last: 0,
                    reach: Reach::default(),
                    free_at: None,
                    control_at: None,
                    hit: 0,
                    guarded: 0,
                    did_hit: false,
                    did_guard: false,
                    other_hit: false,
                    cut_short: false,
                });
            }
            if let Some(open) = &mut enemy.open {
                let attacking = player.move_type() == MoveType::Attack;
                if held {
                    open.cut_short |= open.free_at.is_none();
                    enemy.done.push(*open);
                    enemy.open = None;
                } else if attacking && open.free_at.is_none() {
                    if let Some((left, top, right, bottom)) = attack_area(data, player) {
                        let (x, y) = (player.position.x as i32, player.position.y as i32);
                        let forward = if player.facing.is_left() { x - left } else { right - x };
                        let seen = Reach {
                            forward,
                            top: top - y,
                            bottom: bottom - y,
                        };
                        if open.area_first.is_none() {
                            open.area_first = Some(tick);
                            open.reach = seen;
                        } else {
                            open.reach = Reach {
                                forward: open.reach.forward.max(seen.forward),
                                top: open.reach.top.min(seen.top),
                                bottom: open.reach.bottom.max(seen.bottom),
                            };
                        }
                        open.area_last = tick;
                    }
                } else if !attacking {
                    if open.free_at.is_none() {
                        open.free_at = Some(tick);
                    }
                    if player.has_control() || tick - open.began > LONGEST_FOLLOWED {
                        open.control_at = player.has_control().then_some(tick);
                        enemy.done.push(*open);
                        enemy.open = None;
                    }
                }
            }
            let in_an_attack = enemy.open.filter(|open| open.free_at.is_none());
            // What it fires, by its place and the tick it came.
            let facing_left = player.facing.is_left();
            for projectile in player
                .projectiles
                .iter()
                .filter(|projectile| threatens_on_the_screen(projectile, data))
            {
                if let Some(flight) = enemy
                    .flying
                    .iter_mut()
                    .find(|flight| flight.place == projectile.place && flight.born == projectile.born)
                {
                    flight.last = tick;
                    continue;
                }
                let shown = data.characters.get(projectile.animation_owner);
                let action = shown.animations.at(projectile.animation_index).number;
                let state_of = in_an_attack.map_or(MoveKey::NO_STATE, |open| open.key.state);
                let key = MoveKey::of_flying(MoveSource::Projectile, state_of, action);
                let forward = projectile.velocity.x * if facing_left { -1.0 } else { 1.0 };
                enemy.flying.push(RealFlight {
                    key,
                    place: projectile.place,
                    born: projectile.born,
                    last: tick,
                    speed_forward: (forward * MOTION_FRACTION) as i32,
                    speed_down: (projectile.velocity.y * MOTION_FRACTION) as i32,
                });
                if in_an_attack.is_none() {
                    enemy.starts.push(RealStart {
                        tick,
                        key,
                        counted: false,
                    });
                }
            }
            let (still, over): (Vec<RealFlight>, Vec<RealFlight>) =
                enemy.flying.drain(..).partition(|flight| flight.last == tick);
            enemy.flying = still;
            enemy.flown.extend(over);
            // Its helpers, each time one goes into an attack.
            let mut attacking_now = Vec::new();
            for slot in state.players.in_use() {
                let helper = &state.players[slot];
                if helper.helper.is_none() || state.players.root_slot_of(slot) != enemy.slot {
                    continue;
                }
                if helper.move_type() != MoveType::Attack {
                    continue;
                }
                attacking_now.push(slot);
                if !enemy.helpers_attacking.contains(&slot) && in_an_attack.is_none() {
                    enemy.starts.push(RealStart {
                        tick,
                        key: MoveKey::of_flying(MoveSource::Helper, MoveKey::NO_STATE, helper.animation_number()),
                        counted: false,
                    });
                }
            }
            enemy.helpers_attacking = attacking_now;
            enemy.then = Some(BodyThen {
                state: player.state_number(),
                time: player.time(),
                move_type: player.move_type(),
                in_own_states: player.state_owner == player.character,
            });
        }
        if self.trace.is_some() {
            self.trace_strikes(state, computers, data, tick, lost, &reached_by);
        }
        self.count_shots_ending(state, computers, data);
        self.match_commitments(computers, tick);
    }

    /// Counts the shots of the other side its sight shows being removed and ending harmlessly,
    /// on a tick it left nothing out, and the ticks it was full of threats.
    fn count_shots_ending(&mut self, state: &FightState, computers: &ComputerSeats, data: &FightData) {
        let Some(seat) = computers
            .seats()
            .iter()
            .find(|seat| seat.slot as usize == self.computer_slot)
        else {
            return;
        };
        let sight = seat.sees(state, data);
        let shown = sight.hazards.iter().flatten().count();
        let full = shown == mugen_ai::HAZARDS_SEEN;
        let threats = sight
            .hazards
            .iter()
            .flatten()
            .filter(|hazard| !hazard.is_a_harmless_ending())
            .count();
        self.ticks_full_of_threats += (threats == mugen_ai::HAZARDS_SEEN) as u32;
        let harmless = sight
            .hazards
            .iter()
            .flatten()
            .any(|hazard| hazard.is_a_harmless_ending());
        if full && !harmless {
            return;
        }
        let me = &state.players.roots()[self.computer_slot];
        let mut removing_now = false;
        for slot in state.players.in_use() {
            let player = &state.players[slot];
            if player.side == me.side {
                continue;
            }
            for projectile in &player.projectiles {
                let animations = &data.characters.get(projectile.animation_owner).animations;
                let animation = animations.at(projectile.animation_index);
                let drawn = !projectile.shows_its_ending() || projectile.animation.frame(animation).sprite.group >= 0;
                if !drawn {
                    continue;
                }
                let name = (slot, projectile.place, projectile.born);
                match projectile.phase {
                    mugen_fight::ProjectilePhase::Removing => {
                        removing_now = true;
                        if !self.removing_shown.contains(&name) {
                            self.removing_shown.push(name);
                        }
                    }
                    mugen_fight::ProjectilePhase::Hit | mugen_fight::ProjectilePhase::Cancelled
                        if projectile.shows_its_ending() && !self.endings_shown.contains(&name) =>
                    {
                        self.endings_shown.push(name);
                    }
                    _ => {}
                }
            }
        }
        self.removing_ticks_shown += removing_now as u32;
    }

    /// Keeps what dealt the hit on `tick`, when there was one, and prints what was kept of the
    /// tick each new strike the computer couldn't put down to one thing is of.
    fn trace_strikes(
        &mut self,
        state: &FightState,
        computers: &ComputerSeats,
        data: &FightData,
        tick: u32,
        lost: i32,
        reached_by: &[usize],
    ) {
        let Some(seat) = computers
            .seats()
            .iter()
            .find(|seat| seat.slot as usize == self.computer_slot)
        else {
            return;
        };
        let me = &state.players.roots()[self.computer_slot];
        if lost == 0 && reached_by.is_empty() {
            // Every tick, what flies of the enemies and what the sight shows of it.
            let mut flying = Vec::new();
            for slot in state.players.in_use() {
                let player = &state.players[slot];
                if player.side == me.side {
                    continue;
                }
                for projectile in player.projectiles.iter() {
                    let shown = data.characters.get(projectile.animation_owner);
                    let animation = shown.animations.at(projectile.animation_index);
                    let element_now = shown
                        .collision
                        .element(projectile.boxes_from + projectile.animation.element() as u32);
                    let boxes_now = element_now.has_attack().then(|| {
                        let bounds = element_now.attack_bounds;
                        let sign = if projectile.facing.is_left() { -1.0 } else { 1.0 };
                        let one = projectile.position.x + sign * bounds.top_left.x as f64;
                        let other = projectile.position.x + sign * bounds.bottom_right.x as f64;
                        (
                            one.min(other) as i32,
                            (projectile.position.y + bounds.top_left.y as f64) as i32,
                            one.max(other) as i32,
                            (projectile.position.y + bounds.bottom_right.y as f64) as i32,
                        )
                    });
                    let elements = animation.elements().len() as u32;
                    let with_boxes: Vec<u32> = (0..elements)
                        .filter(|element| shown.collision.element(projectile.boxes_from + element).has_attack())
                        .collect();
                    flying.push(format!(
                        "projectile of slot {slot} phase {:?} action {} at ({:.0}, {:.0}) speed ({:.1}, {:.1}) element {} \
                         of {elements}, hit boxes on elements {with_boxes:?}, boxes now {boxes_now:?}",
                        projectile.phase,
                        animation.number,
                        projectile.position.x,
                        projectile.position.y,
                        projectile.velocity.x,
                        projectile.velocity.y,
                        projectile.animation.element(),
                    ));
                }
                if player.helper.is_some() {
                    flying.push(format!(
                        "helper slot {slot} state {} move {:?} at ({:.0}, {:.0}) attack box {:?}",
                        player.state_number(),
                        player.move_type(),
                        player.position.x,
                        player.position.y,
                        attack_area(data, player)
                    ));
                }
            }
            let sight = seat.sees(state, data);
            let shown: Vec<String> = sight
                .hazards
                .iter()
                .flatten()
                .map(|hazard| {
                    format!(
                        "{:?} hits {} area {:?} motion ({}, {})",
                        hazard.source,
                        hazard.hits,
                        (hazard.area.left, hazard.area.top, hazard.area.right, hazard.area.bottom),
                        hazard.motion.x,
                        hazard.motion.y,
                    )
                })
                .collect();
            let area = sight.me.area;
            if let Some(trace) = &mut self.trace {
                let me_at = (me.position.x as i32, me.position.y as i32, me.state_number());
                trace.told.push_back((
                    tick,
                    format!(
                        "tick {tick}: no hit; own player at {me_at:?} area {:?} struck {} taken {}; \
                         hazards shown {shown:?}; {flying:?}",
                        (area.left, area.top, area.right, area.bottom),
                        sight.struck,
                        sight.damage_taken,
                    ),
                ));
            }
        }
        if lost > 0 || !reached_by.is_empty() {
            let attacker = state
                .players
                .in_use()
                .find(|slot| state.players[*slot].id() == me.get_hit.attacker_id);
            let of_attacker = attacker.map_or("gone".to_string(), |slot| {
                let player = &state.players[slot];
                let projectiles = player
                    .projectiles
                    .iter()
                    .filter(|projectile| projectile.is_live())
                    .count();
                format!(
                    "slot {slot} helper {} state {} move {:?} action {} live projectiles {projectiles} attack box {:?}",
                    player.helper.is_some(),
                    player.state_number(),
                    player.move_type(),
                    player.animation_number(),
                    attack_area(data, player),
                )
            });
            let sight = seat.sees(state, data);
            let hazards: Vec<String> = sight
                .hazards
                .iter()
                .flatten()
                .map(|hazard| {
                    format!(
                        "{:?} hits {} area {:?} named {}",
                        hazard.source,
                        hazard.hits,
                        (hazard.area.left, hazard.area.top, hazard.area.right, hazard.area.bottom),
                        hazard.identity.is_known()
                    )
                })
                .collect();
            let on_screen = state.players.in_use().count();
            let all_live: usize = state
                .players
                .in_use()
                .map(|slot| {
                    state.players[slot]
                        .projectiles
                        .iter()
                        .filter(|projectile| projectile.is_live())
                        .count()
                })
                .sum();
            let area = sight.me.area;
            let told = format!(
                "tick {tick}: lost {lost} guarded {} by slots {reached_by:?} attacker {of_attacker}; own area {:?}; \
                 players in use {on_screen}, live projectiles {all_live}; hazards shown {}: {hazards:?}",
                me.get_hit.guarded,
                (area.left, area.top, area.right, area.bottom),
                hazards.len(),
            );
            if let Some(trace) = &mut self.trace {
                trace.told.push_back((tick, told));
            }
        }
        let delay = self.delay;
        let strikes = seat.player.strikes_read();
        let Some(trace) = &mut self.trace else {
            return;
        };
        while trace.told.len() > TICKS_TRACED {
            trace.told.pop_front();
        }
        let new_nothing = strikes.from_nothing_seen > trace.from_nothing_seen;
        let new_more = strikes.from_more_than_one > trace.from_more_than_one;
        trace.from_nothing_seen = strikes.from_nothing_seen;
        trace.from_more_than_one = strikes.from_more_than_one;
        if new_nothing || new_more {
            let what = if new_nothing { "nothing seen" } else { "more than one" };
            let read = tick.saturating_sub(delay);
            let told: Vec<&String> = trace
                .told
                .iter()
                .filter(|(at, _)| *at + 3 >= read && *at <= read + 1)
                .map(|(_, told)| told)
                .collect();
            println!("strike read at {tick} (of about {read}) put down to {what}: {told:#?}");
        }
    }

    /// Matches what the computer's rings put in on this tick with attacks really begun.
    fn match_commitments(&mut self, computers: &ComputerSeats, tick: u32) {
        let Some(seat) = computers
            .seats()
            .iter()
            .find(|seat| seat.slot as usize == self.computer_slot)
        else {
            return;
        };
        let player = &seat.player;
        for identity in player.enemies_watched() {
            let (Some(slot), Some(ring)) = (seat.enemy_slot(identity), player.commitments_of(identity)) else {
                continue;
            };
            let Some(enemy) = self.enemies.iter_mut().find(|enemy| enemy.slot == slot) else {
                continue;
            };
            let recorded = ring.recorded();
            let new = recorded.saturating_sub(enemy.counted_before) as usize;
            enemy.counted_before = recorded;
            let read_at = tick as i64 - self.delay as i64;
            for committed in ring.newest_first().take(new) {
                self.counted += 1;
                let real = enemy.starts.iter_mut().find(|start| {
                    !start.counted
                        && start.key == committed.identity
                        && (start.tick as i64 - read_at).abs() <= MATCH_WINDOW
                });
                match real {
                    Some(start) => {
                        start.counted = true;
                        self.matched += 1;
                    }
                    None => self.counted_twice_or_unreal += 1,
                }
            }
        }
    }

    /// What the match came to, `player` being the computer's at its end.
    pub fn finish(mut self, computers: &ComputerSeats) -> WatchedTally {
        let mut tally = WatchedTally {
            matches: 1,
            counted: self.counted,
            matched: self.matched,
            counted_twice_or_unreal: self.counted_twice_or_unreal,
            removing_shots_shown: self.removing_shown.len() as u32,
            removing_ticks_shown: self.removing_ticks_shown,
            harmless_endings_shown: self.endings_shown.len() as u32,
            ticks_full_of_threats: self.ticks_full_of_threats,
            ..WatchedTally::default()
        };
        for enemy in &mut self.enemies {
            if let Some(mut open) = enemy.open.take() {
                open.cut_short |= open.free_at.is_none();
                enemy.done.push(open);
            }
            enemy.flown.append(&mut enemy.flying);
            // Begun too late to have been read before the match ended aren't missed.
            let readable_until = self.last_tick.saturating_sub(self.delay + MATCH_WINDOW as u32);
            for start in enemy.starts.iter().filter(|start| start.tick <= readable_until) {
                tally.real_starts += 1;
                tally.missed += !start.counted as u32;
                tally.missed_by_source[start.key.source as usize] += !start.counted as u32;
            }
        }
        let Some(seat) = computers
            .seats()
            .iter()
            .find(|seat| seat.slot as usize == self.computer_slot)
        else {
            return tally;
        };
        let player: &ComputerPlayer = &seat.player;
        let strikes = player.strikes_read();
        tally.strikes_credited = strikes.credited;
        tally.strikes_from_nothing_seen = strikes.from_nothing_seen;
        tally.strikes_from_more_than_one = strikes.from_more_than_one;
        for identity in player.enemies_watched() {
            let (Some(slot), Some(watched)) = (seat.enemy_slot(identity), player.watched_moves_of(identity)) else {
                continue;
            };
            let Some(enemy) = self.enemies.iter().find(|enemy| enemy.slot == slot) else {
                continue;
            };
            tally.evictions += watched.evictions as u32;
            tally.unkept += watched.sightings_unkept as u32;
            tally.sightings += watched.sightings;
            for variant in watched.kept() {
                tally.entries += 1;
                tally.timing_sightings += variant.timing_sightings() as u32;
                if !held_against_truth(variant, enemy, &mut tally) {
                    tally.without_truth += 1;
                }
            }
            let mut real_names: Vec<MoveKey> = enemy.done.iter().map(|real| real.key).collect();
            real_names.extend(enemy.flown.iter().map(|flight| flight.key));
            real_names.sort_by_key(|key| (key.source as u8, key.state, key.action));
            real_names.dedup();
            tally.real_names_not_kept += real_names
                .iter()
                .filter(|key| watched.variants_of(**key).next().is_none())
                .count() as u32;
        }
        tally
    }
}

/// Holds `variant` against the real sightings of its name, into `tally`. Says whether there
/// were any.
fn held_against_truth(variant: &WatchedMove, enemy: &EnemyTruth, tally: &mut WatchedTally) -> bool {
    let key = variant.key;
    let mut misses = Vec::new();
    let mut compare = |field: usize, watched: i32, real: Option<Real>, tolerance: i32, cause: &'static str| {
        let Some(real) = real else {
            return;
        };
        tally.compared[field] += 1;
        if (watched - real.middle).abs() <= tolerance {
            tally.within[field] += 1;
        } else if (real.least - tolerance..=real.most + tolerance).contains(&watched) {
            // Off the middle, and as some real sightings came out: the move itself varies.
            tally.within_the_real_range[field] += 1;
        } else {
            misses.push(Miss {
                key,
                field: FIELDS[field],
                watched,
                real: real.middle,
                tolerance,
                cause,
            });
        }
    };
    if key.source != MoveSource::Body {
        let flights: Vec<&RealFlight> = enemy.flown.iter().filter(|flight| flight.key == key).collect();
        if flights.is_empty() {
            return false;
        }
        if variant.speed.sightings > 0 {
            let real = median(flights.iter().map(|flight| flight.speed_forward).collect());
            compare(
                8,
                variant.speed.forward as i32,
                real,
                SPEED_AGREES as i32,
                "delay or sampling",
            );
            let real = median(flights.iter().map(|flight| flight.speed_down).collect());
            compare(
                8,
                variant.speed.down as i32,
                real,
                SPEED_AGREES as i32,
                "delay or sampling",
            );
        }
        if variant.length.is_seen() {
            let real = median(
                flights
                    .iter()
                    .map(|flight| (flight.last - flight.born + 1) as i32)
                    .collect(),
            );
            compare(
                9,
                variant.length.value as i32,
                real,
                TICKS_AGREE as i32,
                "seen out of the nearest",
            );
        }
        tally.worst.extend(misses);
        return true;
    }
    let of_key: Vec<&RealSighting> = enemy.done.iter().filter(|real| real.key == key).collect();
    if of_key.is_empty() {
        return false;
    }
    // The real sightings that came out as the variant did: hit, guarded, or touching nothing.
    let met = variant.met;
    let outcome = if [Met::HIT_STANDING, Met::HIT_CROUCHING, Met::HIT_IN_THE_AIR]
        .iter()
        .any(|way| met.has(*way))
    {
        Outcome::Hit
    } else if [Met::GUARDED_STANDING, Met::GUARDED_CROUCHING, Met::GUARDED_IN_THE_AIR]
        .iter()
        .any(|way| met.has(*way))
    {
        Outcome::Guarded
    } else {
        Outcome::Nothing
    };
    let alike: Vec<&RealSighting> = of_key
        .iter()
        .copied()
        .filter(|real| real.outcome() == outcome)
        .collect();
    let alike = if alike.is_empty() { of_key.clone() } else { alike };
    let interrupted = alike.iter().any(|real| real.cut_short);
    let attributed = alike.iter().any(|real| real.other_hit);
    let cause_of_timing = if interrupted {
        "interruption"
    } else {
        "delay or sampling"
    };
    let of_each =
        |field: &dyn Fn(&RealSighting) -> Option<i32>| median(alike.iter().filter_map(|real| field(real)).collect());
    if variant.startup.is_seen() {
        let real = of_each(&|real| real.area_first.map(|first| (first - real.began) as i32));
        compare(
            0,
            variant.startup.value as i32,
            real,
            TICKS_AGREE as i32,
            cause_of_timing,
        );
    }
    if variant.reach.sightings > 0 {
        let reach = |pick: fn(&Reach) -> i32| move |real: &RealSighting| real.area_first.map(|_| pick(&real.reach));
        let tolerance = REACH_AGREES as i32;
        let forward = of_each(&reach(|reach| reach.forward));
        let top = of_each(&reach(|reach| reach.top));
        let bottom = of_each(&reach(|reach| reach.bottom));
        compare(1, variant.reach.forward as i32, forward, tolerance, cause_of_timing);
        compare(2, variant.reach.top as i32, top, tolerance, cause_of_timing);
        compare(3, variant.reach.bottom as i32, bottom, tolerance, cause_of_timing);
    }
    if variant.active.is_seen() {
        let real = of_each(&|real| real.area_first.map(|first| (real.area_last - first + 1) as i32));
        compare(
            4,
            variant.active.value as i32,
            real,
            TICKS_AGREE as i32,
            cause_of_timing,
        );
    }
    if variant.length.is_seen() {
        // How long until control was back, which the screen doesn't show: what it shows is
        // when the body was free of the attack.
        let real = of_each(&|real| real.control_at.map(|at| (at - real.began) as i32));
        let free = of_each(&|real| real.free_at.map(|at| (at - real.began) as i32));
        let free_agrees =
            free.is_some_and(|free| (variant.length.value as i32 - free.middle).abs() <= TICKS_AGREE as i32);
        let cause = if free_agrees {
            "free of the attack is not control back"
        } else {
            cause_of_timing
        };
        compare(5, variant.length.value as i32, real, TICKS_AGREE as i32, cause);
    }
    let cause_of_damage = if attributed {
        "wrong attribution"
    } else {
        cause_of_timing
    };
    // Damage comes out differently from one sighting to the next: what a variant says it took
    // is right when one real sighting took as much.
    if variant.damage_on_hit.is_seen() {
        let watched = variant.damage_on_hit.value as i32;
        let real = nearest(
            watched,
            of_key.iter().filter(|real| real.did_hit).map(|real| real.hit).collect(),
        );
        compare(6, watched, real, DAMAGE_AGREES as i32, cause_of_damage);
    }
    if variant.damage_guarded.is_seen() {
        let watched = variant.damage_guarded.value as i32;
        let real = nearest(
            watched,
            of_key
                .iter()
                .filter(|real| real.did_guard)
                .map(|real| real.guarded)
                .collect(),
        );
        compare(7, watched, real, DAMAGE_AGREES as i32, cause_of_damage);
    }
    tally.worst.extend(misses);
    tally.worst.sort_by_key(|miss| std::cmp::Reverse(miss.badness()));
    tally.worst.truncate(WORST_KEPT);
    true
}

/// Whether `projectile` is something that can hit as the screen shows it: in flight, being
/// removed with a picture, or ending in a way that looks on the screen as its flight did. One
/// shown bursting on what it hit, or put out, is over.
fn threatens_on_the_screen(projectile: &mugen_fight::Projectile, data: &FightData) -> bool {
    use mugen_fight::ProjectilePhase;
    if !projectile.shows_its_ending() {
        return true;
    }
    let animations = &data.characters.get(projectile.animation_owner).animations;
    let drawn = projectile
        .animation
        .frame(animations.at(projectile.animation_index))
        .sprite
        .group
        >= 0;
    drawn && projectile.phase == ProjectilePhase::Removing
}
