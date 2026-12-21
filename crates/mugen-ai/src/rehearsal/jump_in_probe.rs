//! Each air move a plain forward jump can make, pressed at a few ticks of that jump
//! by a computer player's own hands ([`Execution`]), against nobody; and the character's idle
//! crouch. Run after the rest of a rehearsal, from the fight as both stood ready; it changes nothing
//! the rest measured. See [`mugen_characters::jump_in_facts`].

use crate::{Action, Execution, OwnSight, Plan, Preparation, Situation};
use mugen_characters::jump_in_facts::{
    launch_kind, ActiveTick, CrouchProfile, JumpInFacts, JumpInMove, KeptBox, Launch, LaunchedJumpIns, OptionStatus,
    PressOption, CROUCH_WATCH_TICKS, LAUNCH_SPEED_TOLERANCE, LEAST_ACTIVE_BEFORE_TOUCHDOWN, MOST_JUMP_IN_MOVES,
    MOST_PRESS_OPTIONS, MOST_TIMELINE_TICKS,
};
use mugen_characters::{MoveCatalog, Stance};
use mugen_expressions::{cell, MoveType, StateType};
use mugen_input::{ButtonSet, PlayerButton};

use super::hostile_boxes::{attacks, Standpoint};
use super::move_probe::{DUMMY, SUBJECT};
use mugen_fight::{screen_limits, FightData, FightState, Player, PERSON_COUNT};

use crate::computer_seat::body_sight;

/// How long a run is given: a jump, its move and its landing, with room.
const MOST_RUN_TICKS: i32 = 300;
/// How long a landing is watched for control.
const MOST_LANDING_TICKS: i32 = 60;
/// How near the edge of the screen its player's axis may come before the run says it was stopped
/// by it, in game units.
const EDGE_ROOM: f64 = 1.0;
/// The other player is put this share of the game's width ahead, out of reach of any jump-in.
const NOBODY_AHEAD_PARTS: f64 = 0.75;
/// How long down is held before the crouch is watched: whatever leads into it is over by then.
const CROUCH_SETTLE_TICKS: i32 = 60;
/// how long forward is held before the walking jump is asked for: past
/// whatever begins a walk, at its pace.
const WALK_TICKS: i32 = 20;
/// how a run forward is asked for: forward held this long, let go
/// this long, then held again, within any command's time for two taps.
const RUN_TAP_TICKS: i32 = 2;
/// How long the run is held before it is let go: past whatever begins a run, at its pace, and no
/// longer, so that the jump after it still has room before the other player (held twenty ticks,
/// the stock character ran into it on most options).
const RUN_HOLD_TICKS: i32 = 6;
/// How long a run let go is given to come to standing free again.
const RUN_STOP_TICKS: i32 = 30;

/// `player`'s speed forward, as it faces, in sixteenths of a game unit a tick.
fn forward_speed(player: &Player) -> i16 {
    let speed = if player.facing.is_left() {
        -player.velocity.x
    } else {
        player.velocity.x
    };
    (speed * crate::MOTION_FRACTION as f64)
        .round()
        .clamp(i16::MIN as f64, i16::MAX as f64) as i16
}

/// where a jump was asked from: the update, the state, the speed forward and
/// the axis.
#[derive(Clone, Copy)]
struct Asked {
    update: i32,
    state: i32,
    speed: i16,
    x: f64,
}

/// the launch of a jump asked as `asked`, seen on `update`, its first in the air.
fn launch_of(asked: Asked, player: &Player, update: i32) -> Launch {
    let ahead = if player.facing.is_left() {
        asked.x - player.position.x
    } else {
        player.position.x - asked.x
    };
    Launch {
        from_state: asked.state,
        from_speed: asked.speed,
        state: player.state_number(),
        speed_forward: forward_speed(player),
        speed_down: (player.velocity.y * crate::MOTION_FRACTION as f64).round() as i16,
        height: player.position.y.round() as i16,
        forward: ahead.round() as i16,
        take_off: (update - asked.update + 1) as i16,
    }
}

/// What one run saw.
#[derive(Default)]
struct RunSeen {
    take_off: Option<i32>,
    pressed: Option<i32>,
    came_out: Option<i32>,
    touchdown: Option<i32>,
    control: Option<i32>,
    landing_state: i32,
    landed_forward: i32,
    /// Ticks on which it could hit: (press-clock tick, forward of the take-off, its boxes).
    active: Vec<(i32, i32, Vec<KeptBox>)>,
    left_the_bounds: bool,
    /// how it left the ground.
    launch: Option<Launch>,
}

struct Prober<'a, 'b> {
    data: &'a FightData<'b>,
    catalog: &'a MoveCatalog,
    player_ticks: u32,
    runs: u32,
}

/// What its own hands see of `me`: enough of a situation for them to carry a jump-in out.
fn own_situation(me: &Player) -> Situation {
    Situation {
        me: OwnSight {
            body: body_sight(me),
            previous_state: me.cells[cell::PREVIOUS_STATE_NUMBER],
            control: me.has_control(),
            ..OwnSight::default()
        },
        opponent_seen: true,
        facing_opponent: true,
        ..Situation::default()
    }
}

/// The boxes of `player`'s attack on this tick, from `from`, when it can hit: an attack definition is
/// active and its element shows attack boxes.
fn attack_boxes(data: &FightData, player: &Player, from: Standpoint) -> Option<Vec<KeptBox>> {
    if !attacks(player) {
        return None;
    }
    let table = &data.characters.get(player.animation_owner).collision;
    let element = table.element(player.boxes_from + player.animation.element() as u32);
    if !element.has_attack() {
        return None;
    }
    let origin = player.position + player.draw_offset;
    let boxes = table
        .attack_boxes(element)
        .iter()
        .map(|found| {
            let extent = from.extent_of(origin, *found, player.facing.is_left());
            KeptBox {
                back: extent.back as i16,
                front: extent.front as i16,
                top: extent.top as i16,
                bottom: extent.bottom as i16,
            }
        })
        .collect();
    Some(boxes)
}

impl Prober<'_, '_> {
    /// The move at `index` set about as a jump-in by the hands from the fight `start` (a launch's:
    /// the other player already out of reach), pressed on `asked` of the press clock, or as
    /// the untimed hands press it for `None`.
    fn run(&mut self, start: &FightState, index: u16, asked: Option<i32>) -> RunSeen {
        self.runs += 1;
        let mut sandbox = start.clone();
        let facing_left = sandbox.players[SUBJECT].facing.is_left();
        let from = Standpoint::of(&sandbox.players[SUBJECT]);
        let state = self.catalog.moves()[index as usize].state;
        let mut hands = Execution::default();
        hands.start(
            Plan {
                action: Action::Move(index),
                preparation: Preparation::JumpIn,
                press_at: asked.map_or(0, |tick| tick.clamp(1, u8::MAX as i32) as u8),
                ..Plan::default()
            },
            0,
        );
        let mut seen = RunSeen {
            landing_state: i32::MIN,
            ..RunSeen::default()
        };
        let mut was_pressing = false;
        let mut asked_from: Option<Asked> = None;
        for update in 1..=MOST_RUN_TICKS {
            let me = &sandbox.players[SUBJECT];
            let clock = seen.take_off.map(|first| update - first);
            let (held, _) = hands.step(&own_situation(me), self.catalog, None);
            hands.held(held);
            if asked_from.is_none() && held.contains(PlayerButton::Up) {
                asked_from = Some(Asked {
                    update,
                    state: me.state_number(),
                    speed: forward_speed(me),
                    x: me.position.x,
                });
            }
            let pressing = hands.is_pressing();
            if pressing && !was_pressing && seen.pressed.is_none() {
                seen.pressed = clock;
            }
            was_pressing = pressing;
            let held: [ButtonSet; PERSON_COUNT] = [held.relative_to_facing(facing_left), ButtonSet::EMPTY];
            sandbox.tick(self.data, held);
            self.player_ticks += sandbox.players.in_use().count() as u32;
            let me = &sandbox.players[SUBJECT];
            let in_the_air = me.state_type() == StateType::Air;
            if in_the_air && seen.take_off.is_none() {
                seen.take_off = Some(update);
                seen.launch = asked_from.map(|asked| launch_of(asked, me, update));
            }
            // The clock of the update just run: the first seen in the air is 0.
            let Some(first) = seen.take_off else {
                if update > MOST_RUN_TICKS / 2 {
                    break;
                }
                continue;
            };
            let tick = update - first;
            if seen.came_out.is_none() && me.state_number() == state && me.state_owner == me.character {
                seen.came_out = Some(tick);
            }
            if seen.touchdown.is_none() {
                let (left, right) = screen_limits(self.data, &sandbox.camera);
                let x = me.position.x;
                let edge = (x - left as f64).min(right as f64 - x);
                let touched = sandbox.players[DUMMY].move_type() == MoveType::BeingHit;
                seen.left_the_bounds |= edge <= EDGE_ROOM || touched;
                if let Some(boxes) = attack_boxes(self.data, me, from) {
                    seen.active.push((tick, from.forward_to(me.position.x) as i32, boxes));
                }
                if !in_the_air {
                    seen.touchdown = Some(tick);
                    seen.landing_state = me.state_number();
                    seen.landed_forward = from.forward_to(me.position.x) as i32;
                }
            } else if seen.control.is_none() && me.has_control() {
                seen.control = Some(tick);
            }
            let landed_for = seen.touchdown.map_or(0, |touchdown| tick - touchdown);
            if seen.control.is_some() || landed_for >= MOST_LANDING_TICKS {
                break;
            }
        }
        seen
    }

    /// The option `seen` came to, its ticks and boxes kept in `kept`.
    fn option_of(seen: &RunSeen, asked: i32, kept: &mut JumpInMove) -> PressOption {
        let never = -1;
        let mut option = PressOption {
            asked: asked as i16,
            pressed: seen.pressed.map_or(never, |tick| tick as i16),
            came_out: seen.came_out.map_or(never, |tick| tick as i16),
            first_active: never,
            last_active: never,
            touchdown: seen.touchdown.map_or(never, |tick| tick as i16),
            control: seen.control.map_or(never, |tick| tick as i16),
            landing_state: seen.landing_state,
            landed_forward: seen.landed_forward as i16,
            first_tick: kept.ticks.len() as u16,
            ..PressOption::default()
        };
        option.status = if seen.came_out.is_none() {
            OptionStatus::DidNotComeOut
        } else if seen.left_the_bounds {
            OptionStatus::LeftTheBounds
        } else if seen.active.is_empty() {
            OptionStatus::NeverHits
        } else if seen.touchdown.is_none()
            || seen.control.is_none()
            || seen.active.last().map_or(0, |last| last.0) - seen.active[0].0 >= MOST_TIMELINE_TICKS
        {
            OptionStatus::Incomplete
        } else {
            OptionStatus::Complete
        };
        if option.status == OptionStatus::Complete {
            option.first_active = seen.active[0].0 as i16;
            option.last_active = seen.active.last().map_or(never, |last| last.0 as i16);
            for (tick, forward, boxes) in &seen.active {
                kept.ticks.push(ActiveTick {
                    tick: *tick as i16,
                    first_box: kept.boxes.len() as u16,
                    box_count: boxes.len() as u8,
                    forward: *forward as i16,
                });
                kept.boxes.extend_from_slice(boxes);
            }
            option.tick_count = kept.ticks.len() as u16 - option.first_tick;
        } else if let Some(first) = seen.active.first() {
            option.first_active = first.0 as i16;
            option.last_active = seen.active.last().map_or(never, |last| last.0 as i16);
        }
        option
    }

    /// The idle crouch: down held from standing ready for [`CROUCH_SETTLE_TICKS`], so that whatever
    /// leads into the crouch is over, then watched for [`CROUCH_WATCH_TICKS`], crouching with control
    /// in one state and showing the same body every tick.
    fn crouch(&mut self, start: &FightState) -> (Option<CrouchProfile>, u8) {
        self.runs += 1;
        let mut sandbox = start.clone();
        let facing_left = sandbox.players[SUBJECT].facing.is_left();
        let down = ButtonSet::EMPTY.with(PlayerButton::Down);
        let mut profile: Option<CrouchProfile> = None;
        for update in 1..=CROUCH_SETTLE_TICKS + CROUCH_WATCH_TICKS {
            sandbox.tick(self.data, [down.relative_to_facing(facing_left), ButtonSet::EMPTY]);
            self.player_ticks += sandbox.players.in_use().count() as u32;
            if update <= CROUCH_SETTLE_TICKS {
                continue;
            }
            let me = &sandbox.players[SUBJECT];
            if !(me.state_type() == StateType::Crouching && me.has_control()) {
                return (None, 1);
            }
            let from = Standpoint::of(me);
            let table = &self.data.characters.get(me.animation_owner).collision;
            let element = table.element(me.boxes_from + me.animation.element() as u32);
            if !element.has_hurt() {
                return (None, 3);
            }
            let origin = me.position + me.draw_offset;
            let boxes: Vec<KeptBox> = table
                .hurt_boxes(element)
                .iter()
                .map(|found| {
                    let extent = from.extent_of(origin, *found, me.facing.is_left());
                    KeptBox {
                        back: extent.back as i16,
                        front: extent.front as i16,
                        top: extent.top as i16,
                        bottom: extent.bottom as i16,
                    }
                })
                .collect();
            match &profile {
                None => {
                    profile = Some(CrouchProfile {
                        state: me.state_number(),
                        boxes,
                    })
                }
                Some(kept) if kept.boxes != boxes || kept.state != me.state_number() => return (None, 2),
                Some(_) => {}
            }
        }
        (profile, 0)
    }

    /// the plain forward jump with nothing pressed in it,
    /// asked for from the fight `start` (a launch's): how it leaves the ground. Up and forward are
    /// held until its player is in the air, as the hands hold them for a jump-in.
    fn plain_jump(&mut self, start: &FightState) -> Option<Launch> {
        self.runs += 1;
        let mut sandbox = start.clone();
        let facing_left = sandbox.players[SUBJECT].facing.is_left();
        let up_forward = ButtonSet::EMPTY.with(PlayerButton::Right).with(PlayerButton::Up);
        let me = &sandbox.players[SUBJECT];
        let asked = Asked {
            update: 1,
            state: me.state_number(),
            speed: forward_speed(me),
            x: me.position.x,
        };
        for update in 1..=MOST_RUN_TICKS / 2 {
            sandbox.tick(
                self.data,
                [up_forward.relative_to_facing(facing_left), ButtonSet::EMPTY],
            );
            self.player_ticks += sandbox.players.in_use().count() as u32;
            let me = &sandbox.players[SUBJECT];
            if me.state_type() == StateType::Air {
                return Some(launch_of(asked, me, update));
            }
        }
        None
    }

    /// `start` after forward is held for [`WALK_TICKS`]: where a
    /// jump-in set about while walking forward is asked from.
    fn walked(&mut self, start: &FightState) -> FightState {
        let mut sandbox = start.clone();
        let facing_left = sandbox.players[SUBJECT].facing.is_left();
        let forward = ButtonSet::EMPTY.with(PlayerButton::Right);
        for _ in 0..WALK_TICKS {
            sandbox.tick(self.data, [forward.relative_to_facing(facing_left), ButtonSet::EMPTY]);
            self.player_ticks += sandbox.players.in_use().count() as u32;
        }
        sandbox
    }

    /// `start` after a run forward, asked for as a person asks for
    /// one (forward tapped, let go, then held for [`RUN_HOLD_TICKS`]) and let go: the first update
    /// its player is back in the state it stands ready in (`stand_state`) with control, while still
    /// sliding forward faster than the launch tolerance. `None` where holding forward that way made
    /// no run (its player in the walk's state `walk_state`, or not faster than the walk's
    /// `walk_speed`, in sixteenths, by more than the tolerance), where it stood ready again no
    /// longer sliding, or not within [`RUN_STOP_TICKS`].
    fn after_a_run(
        &mut self,
        start: &FightState,
        stand_state: i32,
        walk_state: i32,
        walk_speed: i16,
    ) -> Option<FightState> {
        let mut sandbox = start.clone();
        let facing_left = sandbox.players[SUBJECT].facing.is_left();
        let forward = ButtonSet::EMPTY.with(PlayerButton::Right);
        for update in 1..=RUN_TAP_TICKS * 2 + RUN_HOLD_TICKS {
            let let_go = update > RUN_TAP_TICKS && update <= RUN_TAP_TICKS * 2;
            let held = if let_go { ButtonSet::EMPTY } else { forward };
            sandbox.tick(self.data, [held.relative_to_facing(facing_left), ButtonSet::EMPTY]);
            self.player_ticks += sandbox.players.in_use().count() as u32;
        }
        let me = &sandbox.players[SUBJECT];
        let run_state = me.state_number();
        let running = run_state != walk_state && forward_speed(me) > walk_speed.saturating_add(LAUNCH_SPEED_TOLERANCE);
        if !running {
            return None;
        }
        for _ in 0..RUN_STOP_TICKS {
            sandbox.tick(self.data, [ButtonSet::EMPTY, ButtonSet::EMPTY]);
            self.player_ticks += sandbox.players.in_use().count() as u32;
            let me = &sandbox.players[SUBJECT];
            if me.state_type() == StateType::Standing && me.has_control() && me.state_number() == stand_state {
                let sliding = forward_speed(me) > LAUNCH_SPEED_TOLERANCE;
                return sliding.then_some(sandbox);
            }
        }
        None
    }
}

/// the body its player stands ready in, as the fight starts: its hurt boxes,
/// counted from its axis, facing right, up negative. `None` where it isn't standing or shows none.
fn standing_ready(start: &FightState, data: &FightData) -> Option<CrouchProfile> {
    let me = &start.players[SUBJECT];
    if me.state_type() != StateType::Standing {
        return None;
    }
    let from = Standpoint::of(me);
    let table = &data.characters.get(me.animation_owner).collision;
    let element = table.element(me.boxes_from + me.animation.element() as u32);
    if !element.has_hurt() {
        return None;
    }
    let origin = me.position + me.draw_offset;
    let boxes = table
        .hurt_boxes(element)
        .iter()
        .map(|found| {
            let extent = from.extent_of(origin, *found, me.facing.is_left());
            KeptBox {
                back: extent.back as i16,
                front: extent.front as i16,
                top: extent.top as i16,
                bottom: extent.bottom as i16,
            }
        })
        .collect();
    Some(CrouchProfile {
        state: me.state_number(),
        boxes,
    })
}

/// Whether the move at `index` is an attack made in the air from a plain jump: a way of it from the
/// air, with control, that follows no move, outside a mode.
fn from_a_plain_jump(catalog: &MoveCatalog, index: usize) -> bool {
    let profile = &catalog.moves()[index];
    if profile.stance != Stance::Air || !profile.role.attacks() || catalog.attack_of(profile).is_none() {
        return false;
    }
    if catalog.is_made_only_in_a_mode(index as u16) {
        return false;
    }
    catalog.ways_of(profile).iter().any(|way| {
        way.state_types.contains(StateType::Air)
            && way.allowed_count == 0
            && !way.after_contact
            && way.control != Some(false)
    })
}

/// `start` with the other player put `ahead` of the subject, out of
/// reach of any jump-in: what every launch begins from.
fn nobody_near(start: &FightState, ahead: f64) -> FightState {
    let mut sandbox = start.clone();
    let facing_left = sandbox.players[SUBJECT].facing.is_left();
    let x = sandbox.players[SUBJECT].position.x;
    sandbox.players[DUMMY].position.x = if facing_left { x - ahead } else { x + ahead };
    sandbox
}

/// one launch the moves are rehearsed from: the fight as its jump is
/// about to be asked for, and how its plain jump left the ground from there.
#[derive(Clone)]
struct LaunchStart {
    kind: u8,
    fight: FightState,
    launch: Option<Launch>,
}

/// one move's runs from one launch, under way.
struct MoveWork {
    kept: JumpInMove,
    /// The usual press's run, kept until the timed rerun of its press is set against it.
    usual: Option<RunSeen>,
    /// The tick the untimed hands pressed on, and, where its attack came out and it came down, the
    /// last press tick a later option may ask for.
    pressed: i32,
    last_later: Option<i32>,
    /// The later options gone through (0 before the timed rerun is done), and the last press
    /// tick asked.
    later_step: i32,
    asked_before: i32,
}

/// what one run left a move at.
enum Next {
    Done(JumpInMove),
    Going(MoveWork),
}

/// where a jump-in rehearsal is.
enum Stage {
    /// The launches still to be made ready, the standing one first.
    Launches,
    /// The move at `next_move` of [`JumpInRehearsal::moves`] from launch `launch`, under way when
    /// `work` is.
    Moves {
        launch: usize,
        next_move: usize,
        work: Option<Box<MoveWork>>,
    },
    /// The idle crouch.
    Crouch,
    Over,
}

/// the jump-in rehearsal, run a step at a time: a game's worker
/// gives each step a share of player-ticks, `rehearse_moves` gives one step all it needs. Every
/// run starts from a copy of a launch's fight, so what it measures doesn't depend on how it is cut
/// into steps.
pub struct JumpInRehearsal {
    facts: JumpInFacts,
    ahead: f64,
    /// The air moves rehearsed, in the catalog's order, within [`MOST_JUMP_IN_MOVES`].
    moves: Vec<u16>,
    starts: Vec<LaunchStart>,
    stage: Stage,
    /// The steps taken and the most player-ticks one took, for the report.
    steps: u32,
    most_step_ticks: u32,
    /// The most player-ticks one run of a move took so far: the room a step keeps for the next.
    longest_run: u32,
}

/// how many updates any one run of the rehearsal takes at the most,
/// lead-ins included: what a step keeps room for before it begins another.
const MOST_UPDATES_A_RUN: u32 = MOST_RUN_TICKS as u32;
/// How many later press ticks each move is tried at, after the usual one.
const LATER_OPTIONS: i32 = MOST_PRESS_OPTIONS as i32 - 1;

impl JumpInRehearsal {
    /// A rehearsal of `catalog`'s jump-ins, the other player put a share of `game_width` ahead.
    pub(crate) fn new(catalog: &MoveCatalog, game_width: f64) -> Self {
        let mut facts = JumpInFacts {
            rehearsed: true,
            ..JumpInFacts::default()
        };
        let mut moves = Vec::new();
        for index in (0..catalog.moves().len()).filter(|index| from_a_plain_jump(catalog, *index)) {
            if moves.len() >= MOST_JUMP_IN_MOVES {
                facts.left_out += 1;
                continue;
            }
            moves.push(index as u16);
        }
        Self {
            facts,
            ahead: game_width * NOBODY_AHEAD_PARTS,
            moves,
            starts: Vec::new(),
            stage: Stage::Launches,
            steps: 0,
            most_step_ticks: 0,
            longest_run: 0,
        }
    }

    pub fn is_over(&self) -> bool {
        matches!(self.stage, Stage::Over)
    }

    /// What was measured: all of it once it is over.
    pub fn into_facts(self) -> JumpInFacts {
        self.facts
    }

    /// The steps it took and the most player-ticks one of them took.
    pub fn step_counts(&self) -> (u32, u32) {
        (self.steps, self.most_step_ticks)
    }

    /// Goes on from the fight `start` as both stood ready, for about `player_ticks` (a run is never
    /// cut: one begins only while the step has room for the longest run of a move so far, or,
    /// before any, for the longest any run may take; the first of a step always begins). Whether
    /// it is over.
    pub(crate) fn advance(
        &mut self,
        start: &FightState,
        data: &FightData,
        catalog: &MoveCatalog,
        player_ticks: u32,
    ) -> bool {
        if self.is_over() {
            return true;
        }
        let mut prober = Prober {
            data,
            catalog,
            player_ticks: 0,
            runs: 0,
        };
        let most_a_run = MOST_UPDATES_A_RUN * start.players.in_use().count() as u32;
        let mut first = true;
        loop {
            let room = if self.longest_run == 0 {
                most_a_run
            } else {
                self.longest_run
            };
            if self.is_over() || !(first || prober.player_ticks.saturating_add(room) <= player_ticks) {
                break;
            }
            first = false;
            let a_move = matches!(self.stage, Stage::Moves { .. });
            let before = prober.player_ticks;
            self.one_run(start, &mut prober);
            if a_move {
                self.longest_run = self.longest_run.max(prober.player_ticks - before);
            }
        }
        self.facts.player_ticks += prober.player_ticks;
        self.facts.runs += prober.runs;
        self.steps += 1;
        self.most_step_ticks = self.most_step_ticks.max(prober.player_ticks);
        self.is_over()
    }

    /// One unit of the work: the launches made ready, one run of a move, or the crouch.
    fn one_run(&mut self, start: &FightState, prober: &mut Prober) {
        let stage = std::mem::replace(&mut self.stage, Stage::Over);
        self.stage = match stage {
            Stage::Launches => {
                self.ready_launches(start, prober);
                if self.moves.is_empty() {
                    Stage::Crouch
                } else {
                    Stage::Moves {
                        launch: 0,
                        next_move: 0,
                        work: None,
                    }
                }
            }
            Stage::Moves {
                launch,
                next_move,
                work,
            } => {
                let index = self.moves[next_move];
                let next = match work {
                    None => self.usual_run(prober, launch, index),
                    Some(work) => self.later_run(prober, launch, index, *work),
                };
                match next {
                    Next::Going(work) => Stage::Moves {
                        launch,
                        next_move,
                        work: Some(Box::new(work)),
                    },
                    Next::Done(kept) => {
                        self.keep_move(launch, kept);
                        if next_move + 1 < self.moves.len() {
                            Stage::Moves {
                                launch,
                                next_move: next_move + 1,
                                work: None,
                            }
                        } else if launch + 1 < self.starts.len() {
                            Stage::Moves {
                                launch: launch + 1,
                                next_move: 0,
                                work: None,
                            }
                        } else {
                            Stage::Crouch
                        }
                    }
                }
            }
            Stage::Crouch => {
                self.facts.stand = standing_ready(start, prober.data);
                (self.facts.crouch, self.facts.crouch_missing) = prober.crouch(start);
                Stage::Over
            }
            Stage::Over => Stage::Over,
        };
    }

    /// The move at `index` pressed as the untimed hands press it, from launch `launch`.
    fn usual_run(&mut self, prober: &mut Prober, launch: usize, index: u16) -> Next {
        let usual = prober.run(&self.starts[launch].fight, index, None);
        self.count_launch(launch, &usual);
        let mut kept = JumpInMove {
            move_index: index,
            take_off: usual.take_off.map_or(-1, |tick| tick as i16),
            ..JumpInMove::default()
        };
        let Some(pressed) = usual.pressed else {
            let option = Prober::option_of(&usual, -1, &mut kept);
            kept.options.push(option);
            return Next::Done(kept);
        };
        // Later ones, evenly spaced up to the last whose first active tick still comes two ticks
        // or more before touchdown, with the press-to-active ticks the usual press's run took.
        let last_later = match (usual.active.first().map(|seen| seen.0), usual.touchdown) {
            (Some(active), Some(touchdown)) => Some(touchdown - LEAST_ACTIVE_BEFORE_TOUCHDOWN - (active - pressed)),
            _ => None,
        };
        Next::Going(MoveWork {
            kept,
            usual: Some(usual),
            pressed,
            last_later,
            later_step: 0,
            asked_before: pressed,
        })
    }

    /// The next run of a move under way: the usual press's tick asked again of the timed hands (it must come
    /// to the same press, and its option is the one kept), then the later ones.
    fn later_run(&mut self, prober: &mut Prober, launch: usize, index: u16, mut work: MoveWork) -> Next {
        if let Some(usual) = work.usual.take() {
            let timed = prober.run(&self.starts[launch].fight, index, Some(work.pressed));
            self.count_launch(launch, &timed);
            if launch == 0 {
                self.facts.timed_mismatches +=
                    (timed.pressed != usual.pressed || timed.active.len() != usual.active.len()) as u16;
            }
            let first = Prober::option_of(&timed, work.pressed, &mut work.kept);
            work.kept.options.push(first);
        } else if let Some(last) = work.last_later {
            work.later_step += 1;
            let asked = work.pressed + (last - work.pressed) * work.later_step / LATER_OPTIONS;
            if asked > work.asked_before {
                work.asked_before = asked;
                let seen = prober.run(&self.starts[launch].fight, index, Some(asked));
                self.count_launch(launch, &seen);
                let option = Prober::option_of(&seen, asked, &mut work.kept);
                work.kept.options.push(option);
            }
        }
        if work.usual.is_none() && (work.last_later.is_none() || work.later_step >= LATER_OPTIONS) {
            Next::Done(work.kept)
        } else {
            Next::Going(work)
        }
    }

    /// The launches made ready: standing, walking forward, and out of a run where holding forward
    /// that way makes one; each one's plain jump.
    fn ready_launches(&mut self, start: &FightState, prober: &mut Prober) {
        let standing = nobody_near(start, self.ahead);
        let walking = prober.walked(&standing);
        let stand_launch = prober.plain_jump(&standing);
        let walk_launch = prober.plain_jump(&walking);
        self.facts.stand_launch = stand_launch;
        self.facts.walk_launch = walk_launch;
        self.facts.walk_matches = match (&stand_launch, &walk_launch) {
            (Some(stand), Some(walk)) => stand.matches(walk),
            _ => false,
        };
        let after_a_run = match (stand_launch, walk_launch) {
            (Some(stand), Some(walk)) => {
                prober.after_a_run(&standing, stand.from_state, walk.from_state, walk.from_speed)
            }
            _ => None,
        };
        self.starts.push(LaunchStart {
            kind: launch_kind::STANDING,
            fight: standing,
            launch: stand_launch,
        });
        if walk_launch.is_some() {
            self.starts.push(LaunchStart {
                kind: launch_kind::WALKING,
                fight: walking,
                launch: walk_launch,
            });
        }
        if let Some(fight) = after_a_run {
            let launch = prober.plain_jump(&fight);
            if launch.is_some() {
                self.starts.push(LaunchStart {
                    kind: launch_kind::AFTER_A_RUN,
                    fight,
                    launch,
                });
            }
        }
        for launch in &self.starts[1..] {
            self.facts.launched.push(LaunchedJumpIns {
                kind: launch.kind,
                launch: launch.launch.unwrap_or_default(),
                ..LaunchedJumpIns::default()
            });
        }
        if self.moves.is_empty() {
            self.stage = Stage::Crouch;
        }
    }

    /// Counts `seen` against its launch's plain jump.
    fn count_launch(&mut self, launch_at: usize, seen: &RunSeen) {
        let same = match (&self.starts[launch_at].launch, &seen.launch) {
            (Some(plain), Some(launch)) => plain.matches(launch),
            _ => false,
        };
        if same {
            return;
        }
        if launch_at == 0 {
            self.facts.launch_mismatches += 1;
        } else {
            self.facts.launched[launch_at - 1].launch_mismatches += 1;
        }
    }

    fn keep_move(&mut self, launch_at: usize, kept: JumpInMove) {
        if launch_at == 0 {
            self.facts.moves.push(kept);
        } else {
            self.facts.launched[launch_at - 1].moves.push(kept);
        }
    }
}
