//! Stand-ins for people: two fixed opponents with a person's hands and eyes, each varied by its
//! own seeded generator, so that the eight levels can be told apart without someone playing
//! every step. [`StandIn::Newcomer`] is someone who hasn't played fighting games, and
//! [`StandIn::Medium`] someone who has, and plays like it without being good.
//!
//! What they see is what the screen shows, late: where the opponent is, whether it is in the
//! air, crouching or swinging an attack, what it has fired, the two life bars, and of their own
//! player what a person feels in their hands, whether it has control, is in the air, is hit, and
//! whether its move hit or was guarded. They read nothing of the computer they play against,
//! neither its plan nor its buttons, nor the opponent's state numbers.
//!
//! They differ from [`crate::test_tactics`]'s personas, whose numbers come from one person's
//! matches: a persona draws each attack afresh and never changes its play for what happened,
//! guards a fixed share of what it sees, and has no idea of distance beyond walking in. The
//! newcomer here repeats what just worked a couple of times and then wanders off, as a person
//! finding a button does. The medium player keeps a distance, answers a jump and a whiff,
//! guards after being hit, and falls into two or three of the loops [`loops_of`] makes from its
//! character, which it leaves when they stop working: none of that is in a persona.

use mugen_ai::MoveEntry;
use mugen_characters::MoveCatalog;
use mugen_expressions::{cell, MoveType, StateType};
use mugen_fight::{FightData, FightState, Player};
use mugen_input::{ButtonSet, PlayerButton};
use mugen_random::Random;

use crate::simple_loops::{
    loops_of, JumpDirection, LoopFamily, LoopPlayer, LoopSight, LoopStep, Representative, Representatives, SimpleLoop,
};

/// How many ticks of what was seen are kept: more than the slowest sight.
const SIGHT_KEPT: usize = 48;
/// Every share is in a hundred.
const HUNDRED: i32 = 100;
/// How many ticks a button is held for a press, and how many ticks up is held to jump.
const PRESS_TICKS: u8 = 2;
const JUMP_HOLD_TICKS: u8 = 6;
/// A jump that hasn't left the ground this many ticks after up was first held is given up.
const JUMP_GIVE_UP_TICKS: u16 = 30;
/// A person walks in for something for at most this many ticks (two seconds).
const MOST_APPROACH_TICKS: u16 = 120;
/// Life is read off its bar in thousandths of it.
const THOUSANDTHS: i32 = 1000;

/// Who a stand-in is.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum StandIn {
    Newcomer,
    Medium,
}

impl StandIn {
    pub const ALL: [StandIn; 2] = [StandIn::Newcomer, StandIn::Medium];

    pub fn name(self) -> &'static str {
        match self {
            StandIn::Newcomer => "newcomer",
            StandIn::Medium => "medium",
        }
    }
}

/// What a stand-in sees of the opponent on a tick, kept to be read late.
#[derive(Clone, Copy, PartialEq, Debug, Default)]
struct Glimpse {
    /// How far the opponent's axis is, along the floor, in game units.
    distance: f32,
    attacking: bool,
    in_the_air: bool,
    crouching: bool,
    /// How near what threatens the player is: the nearest thing the other side swings or has
    /// fired. `None` when nothing does.
    threat: Option<f32>,
}

/// What a stand-in has seen: each tick's [`Glimpse`], and how late it sees what comes now.
#[derive(Clone, Copy, Debug)]
struct LateSight {
    glimpses: [Glimpse; SIGHT_KEPT],
    ticks: u32,
    late: u8,
    /// Whether something threatened on the tick before, so that a new threat draws a new delay.
    threatened: bool,
}

impl LateSight {
    fn new() -> Self {
        Self {
            glimpses: [Glimpse::default(); SIGHT_KEPT],
            ticks: 0,
            late: 0,
            threatened: false,
        }
    }

    /// Takes in this tick's glimpse, and says what is seen of the tick `late` ticks ago, with
    /// `late` drawn from `delays` for each new threat.
    fn see(&mut self, now: Glimpse, delays: &[u8], random: &mut Random) -> Glimpse {
        if now.threat.is_some() && !self.threatened {
            self.late = delays[random.new_int(0, delays.len() as i32 - 1) as usize];
        }
        self.threatened = now.threat.is_some();
        let place = self.ticks as usize % SIGHT_KEPT;
        self.glimpses[place] = now;
        self.ticks += 1;
        let seen_ticks = self.ticks.saturating_sub(1 + self.late as u32);
        self.glimpses[seen_ticks as usize % SIGHT_KEPT]
    }
}

/// What a stand-in's own player shows it on a tick, besides [`LoopSight`].
#[derive(Clone, Copy, Debug)]
struct Felt {
    /// Its move made contact this tick that it hadn't the tick before: a hit, or a guard.
    landed: bool,
    /// Its player is hit, and was not the tick before.
    newly_hit: bool,
    /// The life left on each bar, the player's own first, in thousandths.
    lives: [i32; 2],
}

/// What a stand-in keeps of its own player between ticks, to tell what is new.
#[derive(Clone, Copy, Debug, Default)]
struct Hands {
    hit_before: bool,
    being_hit_before: bool,
}

impl Hands {
    fn feel(&mut self, me: &Player, opponent: &Player) -> Felt {
        let hit = me.cells[cell::MOVE_HIT] != 0;
        let being_hit = me.move_type() == MoveType::BeingHit;
        let felt = Felt {
            landed: hit && !self.hit_before,
            newly_hit: being_hit && !self.being_hit_before,
            lives: [life_of(me), life_of(opponent)],
        };
        self.hit_before = hit;
        self.being_hit_before = being_hit;
        felt
    }
}

/// What is left on `player`'s life bar, in thousandths of it.
fn life_of(player: &Player) -> i32 {
    player.life().max(0) * THOUSANDTHS / player.life_maximum().max(1)
}

/// Whether something that happens `percent` times in a hundred happens this time.
fn happens(percent: i32, random: &mut Random) -> bool {
    random.new_int(1, HUNDRED) <= percent
}

/// One of `table`, each as likely.
fn drawn<T: Copy>(table: &[T], random: &mut Random) -> T {
    table[random.new_int(0, table.len() as i32 - 1) as usize]
}

/// What a stand-in sees of the fight on a tick: the opponent as it is now, and its own player.
fn glimpse_of(state: &FightState, me: &Player, opponent: &Player) -> Glimpse {
    let away = |x: f64| (x - me.position.x).abs() as f32;
    let mut threat: Option<f32> = None;
    let mut nearer = |distance: f32| threat = Some(threat.map_or(distance, |nearest| nearest.min(distance)));
    for other in state.players.players_in_use().filter(|other| other.side != me.side) {
        for shot in other.projectiles.iter().filter(|shot| shot.is_live()) {
            nearer(away(shot.position.x));
        }
        if other.move_type() == MoveType::Attack {
            nearer(away(other.position.x));
        }
    }
    Glimpse {
        distance: away(opponent.position.x),
        attacking: opponent.move_type() == MoveType::Attack,
        in_the_air: opponent.state_type() == StateType::Air,
        crouching: opponent.state_type() == StateType::Crouching,
        threat,
    }
}

/// A stand-in being played. All of it is plain values, so that a copy of a fight plays on as
/// the fight does.
#[derive(Clone, Copy, Debug)]
pub struct StandInPlayer {
    kind: StandIn,
    random: Random,
    sight: LateSight,
    hands: Hands,
    newcomer: Newcomer,
    medium: Medium,
}

impl StandInPlayer {
    pub fn new(kind: StandIn, seed: i32) -> Self {
        Self {
            kind,
            random: Random::new(seed.max(1)),
            sight: LateSight::new(),
            hands: Hands::default(),
            newcomer: Newcomer::default(),
            medium: Medium::new(),
        }
    }

    /// What the root player in `slot` holds on the next tick of `state`, a fight of `data`. Of
    /// the fight it reads what [`Glimpse`], [`Felt`] and [`LoopSight`] take: nothing else.
    pub fn next_buttons(&mut self, state: &FightState, data: &FightData, slot: usize) -> ButtonSet {
        if !state.is_fought() {
            self.newcomer.end_round();
            self.medium.end_round();
            return ButtonSet::EMPTY;
        }
        let me = &state.players[slot];
        let Some(opponent) = me.faced_opponent(&state.players) else {
            return ButtonSet::EMPTY;
        };
        let opponent = &state.players[opponent];
        let catalog = &data.characters.get(me.character).moves;
        let sight = LoopSight::of(me, opponent, data);
        let felt = self.hands.feel(me, opponent);
        let now = glimpse_of(state, me, opponent);
        match self.kind {
            StandIn::Newcomer => {
                let seen = self.sight.see(now, &NEWCOMER_SIGHT_TICKS, &mut self.random);
                self.newcomer.next(&sight, &seen, &felt, &mut self.random)
            }
            StandIn::Medium => {
                let seen = self.sight.see(now, &MEDIUM_SIGHT_TICKS, &mut self.random);
                self.medium.next(&sight, &seen, &felt, me, catalog, &mut self.random)
            }
        }
    }
}

/// How late the newcomer sees what comes at it, in ticks: drawn anew for each thing that comes.
/// As slow as the personas' newcomer.
const NEWCOMER_SIGHT_TICKS: [u8; 8] = [20, 23, 25, 26, 28, 31, 36, 44];
/// The buttons it may take as favourites, the light ones twice as likely.
const NEWCOMER_BUTTONS: [PlayerButton; 9] = [
    PlayerButton::X,
    PlayerButton::X,
    PlayerButton::A,
    PlayerButton::A,
    PlayerButton::Y,
    PlayerButton::Y,
    PlayerButton::B,
    PlayerButton::Z,
    PlayerButton::C,
];
/// How many favourite buttons it has.
const NEWCOMER_FAVOURITES: usize = 3;
/// How long it lets pass between two things, in ticks: loose timing.
const NEWCOMER_PAUSE_TICKS: [u16; 8] = [4, 8, 12, 18, 25, 35, 50, 80];
/// From how far it presses a button, in written units, whether or not it reaches: loose
/// spacing.
const NEWCOMER_PRESSES_FROM: [u16; 8] = [60, 100, 130, 160, 190, 220, 260, 320];
/// In the air, how near the opponent it presses its button on the way down, in written units.
const NEWCOMER_AIR_PRESS_WITHIN: [u16; 4] = [60, 100, 140, 180];
/// How long it walks or stands when that is what it does, in ticks.
const NEWCOMER_WANDER_TICKS: [u16; 4] = [10, 20, 35, 50];
/// Of a hundred things it does, how many are a button on the ground, a jump at the opponent, a
/// walk in, and the rest standing or stepping back; of a hundred buttons, how many crouching.
const NEWCOMER_PRESS_PERCENT: i32 = 55;
const NEWCOMER_JUMP_PERCENT: i32 = 25;
const NEWCOMER_WALK_IN_PERCENT: i32 = 12;
const NEWCOMER_CROUCH_PERCENT: i32 = 25;
/// Of a hundred jumps at the opponent, how many are made from wherever it stands.
const NEWCOMER_JUMPS_FROM_ANYWHERE_PERCENT: i32 = 50;
/// Of a hundred attacks it sees coming, how many it guards, and for how long.
const NEWCOMER_GUARD_PERCENT: i32 = 10;
const NEWCOMER_GUARD_TICKS: u16 = 20;
/// It guards what it sees within this many written units.
const GUARDS_WITHIN: f32 = 200.0;
/// After something works, how many times more it does it: a couple.
const NEWCOMER_REPEATS: [u8; 2] = [1, 2];

/// Something the newcomer does.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum NewcomerChoice {
    Press { button: PlayerButton, crouching: bool },
    JumpIn { button: PlayerButton },
    WalkIn,
    WalkBack,
    Stand,
}

/// Where the thing under way is.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct NewcomerProgress {
    approach_ticks: u16,
    held_ticks: u16,
    /// Its distance drawn for it: from how far the button is pressed, or how near the opponent
    /// the air button is.
    within: u16,
    jumps_from_anywhere: bool,
    pressed: bool,
    airborne: bool,
    /// Its move hit while it was under way.
    worked: bool,
}

/// What the newcomer keeps.
#[derive(Clone, Copy, Debug, Default)]
struct Newcomer {
    favourites: Option<[PlayerButton; NEWCOMER_FAVOURITES]>,
    doing: Option<NewcomerChoice>,
    progress: NewcomerProgress,
    pause: u16,
    /// What last worked, and how many times more it does it.
    worked: Option<NewcomerChoice>,
    repeats_left: u8,
    guarding_left: u16,
    /// Whether it drew, for the attack it sees now, to guard it.
    drew_for_threat: bool,
}

impl Newcomer {
    fn end_round(&mut self) {
        *self = Self {
            favourites: self.favourites,
            ..Self::default()
        };
    }

    /// What it does next: what worked again, a couple of times, then anything else.
    fn choose(&mut self, favourites: &[PlayerButton; NEWCOMER_FAVOURITES], random: &mut Random) -> NewcomerChoice {
        if let Some(worked) = self.worked {
            if self.repeats_left > 0 {
                self.repeats_left -= 1;
                return worked;
            }
        }
        loop {
            let kind = random.new_int(1, HUNDRED);
            let button = drawn(favourites, random);
            let choice = if kind <= NEWCOMER_PRESS_PERCENT {
                NewcomerChoice::Press {
                    button,
                    crouching: happens(NEWCOMER_CROUCH_PERCENT, random),
                }
            } else if kind <= NEWCOMER_PRESS_PERCENT + NEWCOMER_JUMP_PERCENT {
                NewcomerChoice::JumpIn { button }
            } else if kind <= NEWCOMER_PRESS_PERCENT + NEWCOMER_JUMP_PERCENT + NEWCOMER_WALK_IN_PERCENT {
                NewcomerChoice::WalkIn
            } else if happens(HUNDRED / 2, random) {
                NewcomerChoice::Stand
            } else {
                NewcomerChoice::WalkBack
            };
            // Having repeated it, it wanders to something else.
            if Some(choice) != self.worked {
                self.worked = None;
                return choice;
            }
        }
    }

    fn next(&mut self, sight: &LoopSight, seen: &Glimpse, felt: &Felt, random: &mut Random) -> ButtonSet {
        let favourites = *self.favourites.get_or_insert_with(|| {
            let mut buttons = [PlayerButton::X; NEWCOMER_FAVOURITES];
            for place in 0..NEWCOMER_FAVOURITES {
                buttons[place] = loop {
                    let button = drawn(&NEWCOMER_BUTTONS, random);
                    if !buttons[..place].contains(&button) {
                        break button;
                    }
                };
            }
            buttons
        });
        if felt.landed {
            self.progress.worked = true;
        }
        if sight.being_hit {
            // Hit out of it: whatever it was is over, and it goes on soon after.
            self.doing = None;
            self.pause = 0;
            self.guarding_left = 0;
            return ButtonSet::EMPTY;
        }
        // It rarely guards: once for an attack it sees, by a draw.
        match seen.threat {
            Some(distance) if distance <= GUARDS_WITHIN * sight.unit as f32 => {
                if !self.drew_for_threat {
                    self.drew_for_threat = true;
                    if happens(NEWCOMER_GUARD_PERCENT, random) && sight.free {
                        self.guarding_left = NEWCOMER_GUARD_TICKS;
                    }
                }
            }
            Some(_) => {}
            None => self.drew_for_threat = false,
        }
        if self.guarding_left > 0 {
            self.guarding_left -= 1;
            let held = ButtonSet::EMPTY.with(sight.away);
            return if seen.crouching {
                held.with(PlayerButton::Down)
            } else {
                held
            };
        }
        if self.doing.is_none() {
            if !sight.free {
                return ButtonSet::EMPTY;
            }
            if self.pause > 0 {
                self.pause -= 1;
                return ButtonSet::EMPTY;
            }
            let choice = self.choose(&favourites, random);
            self.doing = Some(choice);
            self.progress = NewcomerProgress {
                within: match choice {
                    NewcomerChoice::Press { .. } => drawn(&NEWCOMER_PRESSES_FROM, random),
                    NewcomerChoice::JumpIn { .. } => drawn(&NEWCOMER_AIR_PRESS_WITHIN, random),
                    _ => drawn(&NEWCOMER_WANDER_TICKS, random),
                },
                jumps_from_anywhere: happens(NEWCOMER_JUMPS_FROM_ANYWHERE_PERCENT, random),
                ..NewcomerProgress::default()
            };
        }
        let Some(doing) = self.doing else {
            return ButtonSet::EMPTY;
        };
        let progress = &mut self.progress;
        let held = match doing {
            NewcomerChoice::Press { button, crouching } => {
                if !progress.pressed {
                    let far = sight.distance > progress.within as f64 * sight.unit;
                    if far && progress.approach_ticks < MOST_APPROACH_TICKS && sight.free {
                        progress.approach_ticks += 1;
                        return ButtonSet::EMPTY.with(sight.toward);
                    }
                    progress.pressed = true;
                }
                progress.held_ticks += 1;
                if progress.held_ticks <= PRESS_TICKS as u16 {
                    let held = ButtonSet::EMPTY.with(button);
                    Some(if crouching { held.with(PlayerButton::Down) } else { held })
                } else if sight.free {
                    None
                } else {
                    Some(ButtonSet::EMPTY)
                }
            }
            NewcomerChoice::JumpIn { button } => {
                if !progress.airborne {
                    if sight.in_the_air {
                        progress.airborne = true;
                        Some(ButtonSet::EMPTY)
                    } else if progress.held_ticks == 0
                        && !progress.jumps_from_anywhere
                        && sight.distance > sight.jump_travel + sight.their_front
                        && progress.approach_ticks < MOST_APPROACH_TICKS
                    {
                        progress.approach_ticks += 1;
                        Some(ButtonSet::EMPTY.with(sight.toward))
                    } else if progress.held_ticks < JUMP_HOLD_TICKS as u16 {
                        progress.held_ticks += 1;
                        Some(ButtonSet::EMPTY.with(PlayerButton::Up).with(sight.toward))
                    } else if progress.held_ticks < JUMP_GIVE_UP_TICKS {
                        // Up is let go, and the jump is waited for.
                        progress.held_ticks += 1;
                        Some(ButtonSet::EMPTY)
                    } else {
                        // The jump never came.
                        None
                    }
                } else if !sight.in_the_air {
                    None
                } else if !progress.pressed
                    && sight.coming_down
                    && sight.distance <= progress.within as f64 * sight.unit
                {
                    progress.pressed = true;
                    Some(ButtonSet::EMPTY.with(button))
                } else {
                    Some(ButtonSet::EMPTY)
                }
            }
            NewcomerChoice::WalkIn | NewcomerChoice::WalkBack | NewcomerChoice::Stand => {
                progress.held_ticks += 1;
                (progress.held_ticks <= progress.within).then(|| match doing {
                    NewcomerChoice::WalkIn => ButtonSet::EMPTY.with(sight.toward),
                    NewcomerChoice::WalkBack => ButtonSet::EMPTY.with(sight.away),
                    _ => ButtonSet::EMPTY,
                })
            }
        };
        match held {
            Some(held) => held,
            None => {
                // Done: what worked is done again a couple of times.
                if self.progress.worked && self.worked.is_none() {
                    self.worked = Some(doing);
                    self.repeats_left = drawn(&NEWCOMER_REPEATS, random);
                }
                self.doing = None;
                self.pause = drawn(&NEWCOMER_PAUSE_TICKS, random);
                ButtonSet::EMPTY
            }
        }
    }
}

/// How late the medium player sees what comes at it, in ticks: about a quarter of a second, a
/// little slower than a person's best reaction.
const MEDIUM_SIGHT_TICKS: [u8; 8] = [13, 14, 15, 16, 17, 18, 20, 24];
/// How far outside its poke's reach it keeps, in written units, drawn again every so often,
/// and how far from that it lets itself be before walking.
const MEDIUM_MARGINS: [u16; 4] = [10, 25, 40, 55];
const MEDIUM_SLACK: f64 = 25.0;
const MEDIUM_MARGIN_TICKS: u16 = 60;
/// How many ticks it lets pass at its distance between two pokes.
const MEDIUM_POKE_TICKS: [u16; 6] = [30, 45, 60, 75, 90, 120];
/// Of a hundred pokes it means, how many are its sweep, where the sweep reaches.
const MEDIUM_SWEEP_PERCENT: i32 = 25;
/// After being hit it guards everything it sees for this long, in ticks (three seconds); before
/// that, this many in a hundred things it sees.
const MEDIUM_WARY_TICKS: u16 = 180;
const MEDIUM_GUARD_PERCENT: i32 = 30;
/// It guards for this long once it starts, in ticks, or until it stops seeing the threat.
const MEDIUM_GUARD_TICKS: u16 = 24;
/// Of a hundred jumps at it, how many it answers with its anti-air, and from how far outside
/// the anti-air's reach, in written units, it sees one coming.
const MEDIUM_ANTI_AIR_PERCENT: i32 = 40;
const MEDIUM_ANTI_AIR_MARGIN: f64 = 30.0;
/// An attack seen this many ticks, that didn't touch it, is an obvious whiff; it punishes this
/// many in a hundred of them, walking in at most this many ticks for it.
const MEDIUM_WHIFF_SEEN_TICKS: u16 = 10;
const MEDIUM_WHIFF_PERCENT: i32 = 60;
const MEDIUM_WHIFF_WALK_TICKS: u16 = 20;
/// How much farther than a move reaches a short walk takes it, in written units: about what a
/// walk forward covers in those ticks.
const MEDIUM_WHIFF_WALK_REACH: f64 = 40.0;
/// How many loops of its character it has, falls into one every so many ticks at its distance
/// by this chance in a hundred, and keeps to one for at most a drawn time (five to ten seconds).
const MEDIUM_LOOPS: usize = 3;
const MEDIUM_LOOP_EVERY_TICKS: u16 = 90;
const MEDIUM_LOOP_PERCENT: i32 = 35;
const MEDIUM_LOOP_TICKS: [u16; 4] = [300, 420, 500, 600];
/// A loop has stopped working once it lost this many thousandths of a life bar more than it
/// took since it was begun: two ordinary hits.
const MEDIUM_LOOP_GIVES_UP_AT: i32 = 120;

/// What the medium player is about.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum MediumDoing {
    /// Keeping its distance.
    #[default]
    Spacing,
    /// Entering a move of its character's, walking in first for at most so many ticks, and
    /// whether its buttons have begun.
    Entering {
        walk_ticks: u16,
        started: bool,
    },
    Guarding {
        ticks_left: u16,
    },
    /// Playing one of its loops, by its place.
    Looping {
        place: u8,
        ticks_left: u16,
    },
}

/// What the medium player keeps.
#[derive(Clone, Copy, Debug)]
struct Medium {
    representatives: Representatives,
    catalog_digest: Option<u64>,
    loops: [Option<SimpleLoop>; MEDIUM_LOOPS],
    /// What each loop came to the times it was played, in thousandths of a life bar: what it took
    /// less what it lost.
    worth: [i32; MEDIUM_LOOPS],
    /// The loop that last stopped working, which it doesn't go back to next.
    given_up: Option<u8>,
    loop_player: LoopPlayer,
    /// The life bars as a loop was begun, its own first.
    lives_at_loop: [i32; 2],
    doing: MediumDoing,
    entry: MoveEntry,
    /// The move being entered, once walked in for.
    entering: Option<Representative>,
    margin: u16,
    margin_ticks: u16,
    poke_wait: u16,
    loop_wait: u16,
    wary_left: u16,
    /// Whether it drew, for what it sees now, to guard it, or to answer the jump.
    drew_for_threat: bool,
    drew_for_jump: bool,
    /// How long it has seen the opponent swing without being touched, and whether it drew for
    /// this swing.
    whiff_seen: u16,
    drew_for_whiff: bool,
}

impl Medium {
    fn new() -> Self {
        Self {
            representatives: Representatives::default(),
            catalog_digest: None,
            loops: [None; MEDIUM_LOOPS],
            worth: [0; MEDIUM_LOOPS],
            given_up: None,
            loop_player: LoopPlayer::new(SimpleLoop::of(&[LoopStep::Plain(
                crate::simple_loops::PlainAction::StandStill,
            )])),
            lives_at_loop: [0; 2],
            doing: MediumDoing::Spacing,
            entry: MoveEntry::default(),
            entering: None,
            margin: MEDIUM_MARGINS[0],
            margin_ticks: 0,
            poke_wait: MEDIUM_POKE_TICKS[0],
            loop_wait: MEDIUM_LOOP_EVERY_TICKS,
            wary_left: 0,
            drew_for_threat: false,
            drew_for_jump: false,
            whiff_seen: 0,
            drew_for_whiff: false,
        }
    }

    /// A round is over: what was under way is dropped, and what it knows of its loops kept.
    fn end_round(&mut self) {
        self.doing = MediumDoing::Spacing;
        self.entry = MoveEntry::default();
        self.entering = None;
        self.wary_left = 0;
        self.whiff_seen = 0;
        self.loop_player.restart();
    }

    /// Its character's loops, drawn once: two or three of those a person falls into, of the
    /// plainer families, with no jump back or up in them.
    fn know(&mut self, catalog: &MoveCatalog, random: &mut Random) {
        if self.catalog_digest == Some(catalog.digest()) {
            return;
        }
        self.catalog_digest = Some(catalog.digest());
        self.representatives = Representatives::of(catalog);
        let plain_jumps = |simple: &SimpleLoop| {
            simple.steps().iter().all(|step| {
                !matches!(
                    step,
                    LoopStep::Jump {
                        direction: JumpDirection::Up | JumpDirection::Back,
                        ..
                    }
                )
            })
        };
        let mut candidates: Vec<SimpleLoop> = loops_of(&self.representatives)
            .into_iter()
            .filter(|made| {
                matches!(
                    made.family,
                    LoopFamily::Repeated | LoopFamily::InTurn | LoopFamily::ThreeSteps | LoopFamily::TriedNext
                )
            })
            .map(|made| made.simple)
            .filter(plain_jumps)
            .collect();
        self.loops = [None; MEDIUM_LOOPS];
        for place in 0..MEDIUM_LOOPS {
            if candidates.is_empty() {
                break;
            }
            let picked = random.new_int(0, candidates.len() as i32 - 1) as usize;
            self.loops[place] = Some(candidates.remove(picked));
        }
    }

    /// Starts entering `picked`, walking in for it at most `walk_ticks`.
    fn enter(&mut self, picked: Representative, walk_ticks: u16) {
        self.entering = Some(picked);
        self.doing = MediumDoing::Entering {
            walk_ticks,
            started: false,
        };
        self.entry = MoveEntry::default();
    }

    /// The loop it falls into now: the one that has done best, never the one that just stopped
    /// working, of two as good the first.
    fn loop_to_fall_into(&self) -> Option<u8> {
        (0..MEDIUM_LOOPS as u8)
            .filter(|place| self.loops[*place as usize].is_some() && Some(*place) != self.given_up)
            .max_by_key(|place| (self.worth[*place as usize], -(*place as i32)))
    }

    fn next(
        &mut self,
        sight: &LoopSight,
        seen: &Glimpse,
        felt: &Felt,
        me: &Player,
        catalog: &MoveCatalog,
        random: &mut Random,
    ) -> ButtonSet {
        self.know(catalog, random);
        if felt.newly_hit {
            self.wary_left = MEDIUM_WARY_TICKS;
        }
        self.wary_left = self.wary_left.saturating_sub(1);
        // A swing seen while it is free and untouched is a whiff once it has lasted.
        if seen.attacking && sight.free {
            self.whiff_seen = self.whiff_seen.saturating_add(1);
        } else if !seen.attacking {
            self.whiff_seen = 0;
            self.drew_for_whiff = false;
        }
        if !seen.in_the_air {
            self.drew_for_jump = false;
        }
        if seen.threat.is_none() {
            self.drew_for_threat = false;
        }
        self.leave_a_loop_that_is_over(sight, felt);
        if self.doing == MediumDoing::Spacing && sight.free {
            self.decide(sight, seen, felt, random);
        }
        self.act(sight, seen, me, catalog)
    }

    /// Leaves the loop it plays, once free, when it has stopped working or has lasted its time,
    /// and keeps what it came to.
    fn leave_a_loop_that_is_over(&mut self, sight: &LoopSight, felt: &Felt) {
        let MediumDoing::Looping { place, ticks_left } = self.doing else {
            return;
        };
        let lost = self.lives_at_loop[0] - felt.lives[0];
        let took = self.lives_at_loop[1] - felt.lives[1];
        let net = took - lost;
        let stopped_working = net <= -MEDIUM_LOOP_GIVES_UP_AT;
        if sight.free && (stopped_working || ticks_left == 0) {
            self.worth[place as usize] = self.worth[place as usize].saturating_add(net);
            self.given_up = stopped_working.then_some(place);
            self.doing = MediumDoing::Spacing;
            self.loop_wait = MEDIUM_LOOP_EVERY_TICKS;
        } else {
            self.doing = MediumDoing::Looping {
                place,
                ticks_left: ticks_left.saturating_sub(1),
            };
        }
    }

    /// What it sets about, free at its distance: an answer to a jump, a guard, a punished whiff,
    /// a loop, a poke, in that order, each by its chance; or nothing, and it keeps spacing.
    fn decide(&mut self, sight: &LoopSight, seen: &Glimpse, felt: &Felt, random: &mut Random) {
        let unit = sight.unit;
        if seen.in_the_air && !self.drew_for_jump {
            if let Some(anti_air) = self.representatives.anti_air {
                let reach = anti_air.reach as f64 + sight.their_front + MEDIUM_ANTI_AIR_MARGIN * unit;
                if seen.distance as f64 <= reach {
                    self.drew_for_jump = true;
                    if happens(MEDIUM_ANTI_AIR_PERCENT, random) {
                        return self.enter(anti_air, 0);
                    }
                }
            }
        }
        if let Some(distance) = seen.threat {
            if distance <= GUARDS_WITHIN * unit as f32 && !self.drew_for_threat {
                self.drew_for_threat = true;
                if self.wary_left > 0 || happens(MEDIUM_GUARD_PERCENT, random) {
                    self.doing = MediumDoing::Guarding {
                        ticks_left: MEDIUM_GUARD_TICKS,
                    };
                    return;
                }
            }
        }
        if self.whiff_seen >= MEDIUM_WHIFF_SEEN_TICKS && !self.drew_for_whiff {
            self.drew_for_whiff = true;
            let punish = [
                self.representatives.sweep,
                self.representatives.poke,
                self.representatives.quick_low,
            ]
            .into_iter()
            .flatten()
            .find(|picked| sight.reaches(picked.reach + (MEDIUM_WHIFF_WALK_REACH * unit) as i32));
            if let Some(punish) = punish.filter(|_| happens(MEDIUM_WHIFF_PERCENT, random)) {
                return self.enter(punish, MEDIUM_WHIFF_WALK_TICKS);
            }
        }
        self.loop_wait = self.loop_wait.saturating_sub(1);
        if self.loop_wait == 0 {
            self.loop_wait = MEDIUM_LOOP_EVERY_TICKS;
            if happens(MEDIUM_LOOP_PERCENT, random) {
                if let Some(place) = self.loop_to_fall_into() {
                    let simple = self.loops[place as usize].expect("a loop at its place");
                    self.loop_player = LoopPlayer::new(simple).seeded(random.new_int(1, i32::MAX));
                    self.lives_at_loop = felt.lives;
                    self.doing = MediumDoing::Looping {
                        place,
                        ticks_left: drawn(&MEDIUM_LOOP_TICKS, random),
                    };
                    return;
                }
            }
        }
        self.margin_ticks = self.margin_ticks.saturating_sub(1);
        if self.margin_ticks == 0 {
            self.margin = drawn(&MEDIUM_MARGINS, random);
            self.margin_ticks = MEDIUM_MARGIN_TICKS;
        }
        self.poke_wait = self.poke_wait.saturating_sub(1);
        if self.poke_wait == 0 {
            self.poke_wait = drawn(&MEDIUM_POKE_TICKS, random);
            let sweep = (self.representatives.sweep)
                .filter(|sweep| sight.reaches(sweep.reach) && happens(MEDIUM_SWEEP_PERCENT, random));
            if let Some(picked) = sweep.or(self.poke()) {
                if sight.distance <= self.wanted_distance(sight) + MEDIUM_SLACK * unit {
                    self.enter(picked, MEDIUM_WHIFF_WALK_TICKS);
                }
            }
        }
    }

    /// Its poke: the standing quick normal that reaches farthest, or what comes nearest to one.
    fn poke(&self) -> Option<Representative> {
        let representatives = &self.representatives;
        representatives
            .poke
            .or(representatives.jab)
            .or(representatives.quick_low)
    }

    /// The distance it keeps: just outside its poke's reach of the opponent's body.
    fn wanted_distance(&self, sight: &LoopSight) -> f64 {
        let reach = self.poke().map_or(0, |poke| poke.reach) as f64 + sight.their_front;
        reach + self.margin as f64 * sight.unit
    }

    /// What it holds for what it is about.
    fn act(&mut self, sight: &LoopSight, seen: &Glimpse, me: &Player, catalog: &MoveCatalog) -> ButtonSet {
        match self.doing {
            MediumDoing::Looping { .. } => return self.loop_player.next_seen(me, catalog, sight),
            MediumDoing::Entering { walk_ticks, started } => {
                let Some(picked) = self.entering else {
                    self.doing = MediumDoing::Spacing;
                    return self.spacing(sight);
                };
                if !started {
                    if sight.being_hit {
                        self.entering = None;
                        self.doing = MediumDoing::Spacing;
                        return ButtonSet::EMPTY;
                    }
                    if !sight.free {
                        return ButtonSet::EMPTY;
                    }
                    if !sight.reaches(picked.reach) && walk_ticks > 0 {
                        self.doing = MediumDoing::Entering {
                            walk_ticks: walk_ticks - 1,
                            started,
                        };
                        return ButtonSet::EMPTY.with(sight.toward);
                    }
                    self.entry.start(picked.index);
                    self.doing = MediumDoing::Entering {
                        walk_ticks,
                        started: true,
                    };
                }
                if let Some(held) = self.entry.step(me, catalog) {
                    return held;
                }
                self.entering = None;
                self.doing = MediumDoing::Spacing;
            }
            MediumDoing::Guarding { ticks_left } => {
                if ticks_left > 0 && seen.threat.is_some() {
                    self.doing = MediumDoing::Guarding {
                        ticks_left: ticks_left - 1,
                    };
                    let held = ButtonSet::EMPTY.with(sight.away);
                    return if seen.in_the_air {
                        held
                    } else {
                        held.with(PlayerButton::Down)
                    };
                }
                self.doing = MediumDoing::Spacing;
            }
            MediumDoing::Spacing => {}
        }
        if !sight.free {
            return ButtonSet::EMPTY;
        }
        self.spacing(sight)
    }

    /// Walks to its distance, and stands there.
    fn spacing(&self, sight: &LoopSight) -> ButtonSet {
        let wanted = self.wanted_distance(sight);
        let slack = MEDIUM_SLACK * sight.unit;
        if sight.distance > wanted + slack {
            ButtonSet::EMPTY.with(sight.toward)
        } else if sight.distance < wanted - slack {
            ButtonSet::EMPTY.with(sight.away)
        } else {
            ButtonSet::EMPTY
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_newcomer_does_what_worked_a_couple_of_times_then_something_else() {
        let mut newcomer = Newcomer::default();
        let favourites = [PlayerButton::X, PlayerButton::A, PlayerButton::Y];
        let mut random = Random::new(7);
        let worked = NewcomerChoice::Press {
            button: PlayerButton::A,
            crouching: true,
        };
        newcomer.worked = Some(worked);
        newcomer.repeats_left = 2;
        assert_eq!(newcomer.choose(&favourites, &mut random), worked);
        assert_eq!(newcomer.choose(&favourites, &mut random), worked);
        for _ in 0..20 {
            assert_ne!(newcomer.choose(&favourites, &mut random), worked);
        }
    }

    #[test]
    fn late_sight_shows_what_was_there_its_delay_ago() {
        let mut sight = LateSight::new();
        let mut random = Random::new(3);
        let at = |distance: f32| Glimpse {
            distance,
            threat: Some(distance),
            ..Glimpse::default()
        };
        let delays = [5u8];
        let mut seen = Vec::new();
        for tick in 0..10 {
            seen.push(sight.see(at(tick as f32), &delays, &mut random).distance);
        }
        // Five ticks late: the tick 9 sees is tick 4.
        assert_eq!(seen[9], 4.0);
    }
}
