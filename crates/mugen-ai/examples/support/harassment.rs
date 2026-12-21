//! The scripted opponents that harass: each does one thing over and over, the way a person
//! does who has found something that works. They are what shows whether a computer player
//! comes to answer what it is shown again and again.
//!
//! - One fires from far and backs off: a plain attack that leads into what the character
//!   fires, when its catalog has such a string, else what it fires by itself, else its
//!   longest attack from where that reaches. Of several things it fires it takes the one
//!   that lands where its opponent stands, and it gives ground no farther than that reaches.
//! - One lands on its opponent: it enters the move its catalog measured to carry its player
//!   farthest forward, from as far as that goes, and strikes as it arrives.
//! - One makes the same single move every so many ticks, from where it lands.
//! - One baits: it shows the first part of what the first does, and follows it only half the
//!   time, by its own draw.
//! - One changes when it is answered: it keeps to one of these patterns until its attacks
//!   were guarded, or it was hit, three times, and goes on to the next.
//! - One fires and retreats: it fires what it fires from where it stands, gives ground, and
//!   fires again, coming no nearer.
//! - One relocates and strikes: with the quickest move that only moves its player a long way
//!   at once, it gets past its opponent, strikes as it lands, gives ground, and does it again.
//!
//! Like the other scripts made from a catalog, they pick their moves by what the catalog
//! says and by nothing else, and press them as a person does.

use mugen_characters::{AttackKind, MoveCatalog, MoveProfile, MoveRole, MoveWay, Stance};
use mugen_expressions::{cell, MoveType};
use mugen_fight::{is_common_guard_state, Player};
use mugen_input::ButtonSet;
use mugen_random::Random;

use super::move_picks::{starts_from_control, PickedMove};
use super::{CatalogPlay, Scene, REPEAT_INSIDE};

/// For how many ticks a script that backs off gives ground after it did its thing.
const BACK_OFF_TICKS: u16 = 40;
/// A move carries its player when it ends at least this far forward of where it started, in
/// the units a script's distances are written in.
const LEAST_CARRY: f64 = 40.0;
/// The script that baits follows what it showed one time in this many.
const BAIT_FOLLOWS_ONE_IN: i32 = 2;
/// How often the script that makes one move every so often makes it, unless it is told: a
/// second and a half.
pub const EVERY_TICKS: u32 = 90;
/// How many strings of a character's are kept: as many as things it fires are
/// ([`RANGED_KEPT`](super::move_picks::RANGED_KEPT)).
const STRINGS_KEPT: usize = 8;
/// A move relocates its player when it carries it at least this far, in the units a script's
/// distances are written in, within [`RELOCATION_TICKS`]: farther than a dash goes in as long,
/// about a third of the screen.
const LEAST_RELOCATION: f64 = 150.0;
const RELOCATION_TICKS: i32 = 30;
/// How many of a character's moves that relocate it are kept, quickest first: the quickest
/// may go too short a way for the script, which knows its distances' unit.
const RELOCATIONS_KEPT: usize = 4;
/// How many times the script that changes has to be answered before it does.
const ANSWERS_BEFORE_A_CHANGE: u8 = 3;

/// A plain attack and what is fired out of it: the catalog says the second can be made from
/// the state of the first without waiting for it to touch.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct FiredString {
    pub lead_in: PickedMove,
    pub fired: PickedMove,
}

/// The move that carries its player farthest forward: its place in the catalog and how far
/// it carries, in game units.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct CarryingMove {
    pub index: u16,
    pub carries: i32,
}

/// The moves the scripts that harass play with, besides those every script made from a
/// catalog has.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct HarassmentPicks {
    /// A string for each thing the character fires that has one, in the catalog's order.
    pub strings: [Option<FiredString>; STRINGS_KEPT],
    pub carrying: Option<CarryingMove>,
    /// The moves that relocate its player forward at once, quickest first.
    pub relocating: [Option<RelocatingMove>; RELOCATIONS_KEPT],
}

/// A move that attacks nothing and carries its player a long way at once: its place in the
/// catalog, how far forward it carries, in game units, in how many ticks, and its cost.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct RelocatingMove {
    pub index: u16,
    pub carries: i32,
    pub ticks: i32,
    pub power_cost: i32,
}

/// Whether `profile` is made on the ground.
fn is_on_the_ground(profile: &MoveProfile) -> bool {
    matches!(profile.stance, Stance::Standing | Stance::Crouching)
}

impl HarassmentPicks {
    pub fn of(catalog: &MoveCatalog) -> Self {
        let mut strings = [None; STRINGS_KEPT];
        let found = (0..catalog.moves().len()).filter_map(|index| fired_string_of(catalog, index));
        for (kept, string) in strings.iter_mut().zip(found) {
            *kept = Some(string);
        }
        Self {
            strings,
            carrying: carrying_move_of(catalog),
            relocating: relocating_moves_of(catalog),
        }
    }
}

/// `profile`, at `index` of `catalog`, as a move picked, with how it reaches.
fn picked_attack(catalog: &MoveCatalog, index: usize, profile: &MoveProfile) -> Option<(PickedMove, AttackKind)> {
    let attack = catalog.attack_of(profile)?;
    let picked = PickedMove {
        index: index as u16,
        reach: attack.reach.front,
        power_cost: profile.power_cost,
    };
    Some((picked, attack.kind))
}

/// The string that ends in the move at `fired_index`, when that fires something on the
/// ground and one of its ways allows it from the state of a strike without asking for control
/// or for the strike to have touched: the first such strike made on the ground by someone
/// standing free, at no cost.
fn fired_string_of(catalog: &MoveCatalog, fired_index: usize) -> Option<FiredString> {
    let moves = catalog.moves();
    let fired = &moves[fired_index];
    let (fired_pick, kind) = picked_attack(catalog, fired_index, fired)?;
    if kind != AttackKind::Projectile || !fired.role.attacks() || !is_on_the_ground(fired) {
        return None;
    }
    let from_a_state = |way: &&MoveWay| way.allowed_count > 0 && !way.after_contact && way.control != Some(true);
    let leads_into = |way: &MoveWay| {
        moves.iter().enumerate().find_map(|(index, lead_in)| {
            let (pick, kind) = picked_attack(catalog, index, lead_in)?;
            let leads = kind == AttackKind::Strike
                && lead_in.power_cost == 0
                && lead_in.state != fired.state
                && is_on_the_ground(lead_in)
                && starts_from_control(catalog, lead_in)
                && catalog.way_allows_state(way, lead_in.state);
            leads.then_some(pick)
        })
    };
    let lead_in = catalog
        .ways_of(fired)
        .iter()
        .filter(from_a_state)
        .find_map(leads_into)?;
    Some(FiredString {
        lead_in,
        fired: fired_pick,
    })
}

/// The move made on the ground by someone standing free, at no cost, that a rehearsal
/// measured to end farthest forward of where it started: an attack, or a move that only
/// moves. Of two that carry as far, the one written first.
fn carrying_move_of(catalog: &MoveCatalog) -> Option<CarryingMove> {
    let from_here = |profile: &MoveProfile| {
        profile.power_cost == 0 && is_on_the_ground(profile) && starts_from_control(catalog, profile)
    };
    let attacks = catalog.moves().iter().enumerate().filter_map(|(index, profile)| {
        let attack = catalog.attack_of(profile)?;
        from_here(profile).then_some(CarryingMove {
            index: index as u16,
            carries: attack.ends_forward,
        })
    });
    // One a rehearsal didn't see the end of carried its player nowhere it was then free.
    let ended = catalog
        .measurements()
        .movements
        .iter()
        .filter(|movement| movement.ticks.is_some());
    let movements = ended.filter_map(|movement| {
        let profile = catalog.moves().get(movement.move_index as usize)?;
        from_here(profile).then_some(CarryingMove {
            index: movement.move_index,
            carries: movement.travel,
        })
    });
    attacks
        .chain(movements)
        .filter(|carrying| carrying.carries > 0)
        .min_by_key(|carrying| (-carrying.carries, carrying.index))
}

/// The moves made on the ground by someone standing free that attack nothing, aren't a run or
/// a hop, and a rehearsal measured to carry their player forward within [`RELOCATION_TICKS`],
/// with nothing of its side hitting meanwhile: the quickest first, of two as quick the one
/// that carries farther, and of two as far the one written first. Their cost is paid for when
/// there is the power. Which goes far enough to be a relocation is for the script to say,
/// which knows its distances' unit.
fn relocating_moves_of(catalog: &MoveCatalog) -> [Option<RelocatingMove>; RELOCATIONS_KEPT] {
    let mut kept = [None; RELOCATIONS_KEPT];
    let movements = catalog.measurements().movements.iter();
    let mut found: Vec<RelocatingMove> = movements
        .filter_map(|movement| {
            let profile = catalog.moves().get(movement.move_index as usize)?;
            let ticks = movement.ticks?;
            let relocates = catalog.attack_of(profile).is_none()
                && !matches!(profile.role, MoveRole::Dash | MoveRole::BackDash)
                && !movement.shows_attack
                && is_on_the_ground(profile)
                && starts_from_control(catalog, profile)
                && movement.travel > 0
                && (1..=RELOCATION_TICKS).contains(&ticks);
            relocates.then_some(RelocatingMove {
                index: movement.move_index,
                carries: movement.travel,
                ticks,
                power_cost: profile.power_cost,
            })
        })
        .collect();
    found.sort_by_key(|relocating| (relocating.ticks, -relocating.carries, relocating.index));
    for (kept, relocating) in kept.iter_mut().zip(found) {
        *kept = Some(relocating);
    }
    kept
}

/// Where an attack lands, forward of where its player stood as it started, in game units:
/// from the back of what it first hits with to the farthest it was seen to hit.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct HitSpan {
    near: i32,
    far: i32,
}

impl HitSpan {
    /// Where `picked` lands, as `catalog` has it: no farther than its reach when the catalog
    /// knows no more of it.
    fn of(catalog: &MoveCatalog, picked: PickedMove) -> Self {
        let attack = catalog
            .moves()
            .get(picked.index as usize)
            .and_then(|profile| catalog.attack_of(profile));
        match attack {
            Some(attack) => Self {
                near: attack.reach.back,
                far: attack.farthest_front.max(attack.reach.front),
            },
            None => Self {
                near: 0,
                far: picked.reach,
            },
        }
    }
}

/// What a script that harasses is at.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
enum Phase {
    /// About to do its thing, once it stands where it does it from.
    #[default]
    Ready,
    /// It showed the first part, and follows it or doesn't.
    Told { follows: bool },
    /// The move that carries it is under way.
    Arriving,
    /// Giving ground.
    Backing { ticks_left: u16 },
}

/// A move to start on once the one being entered is seen to have come out.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
struct FollowUp {
    after: u16,
    index: u16,
}

/// The patterns the script that changes goes through, in turn.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Pattern {
    /// Its longest attack on the ground, over and over.
    Repeat,
    JumpIns,
    FromFar,
}

const PATTERNS: [Pattern; 3] = [Pattern::Repeat, Pattern::JumpIns, Pattern::FromFar];

/// What a script that harasses keeps between ticks: plain values, so that a copy plays on as
/// the script does.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct HarassmentPlay {
    picks: HarassmentPicks,
    phase: Phase,
    follow: Option<FollowUp>,
    /// The tick of its script on which the one move made every so often is next made.
    next_at: u32,
    /// Which of [`PATTERNS`] the script that changes plays, how many times it was answered
    /// in it, and whether its attack was guarded and it was being hit on the last tick.
    pattern: u8,
    answers: u8,
    was_guarded: bool,
    was_hit: bool,
}

impl HarassmentPlay {
    pub fn pick_from(&mut self, catalog: &MoveCatalog) {
        self.picks = HarassmentPicks::of(catalog);
    }

    /// What is carried into the next round: everything but what it was in the middle of.
    pub fn between_rounds(self) -> Self {
        Self {
            phase: Phase::Ready,
            follow: None,
            was_guarded: false,
            was_hit: false,
            ..self
        }
    }

    pub fn pattern(&self) -> Pattern {
        PATTERNS[self.pattern as usize % PATTERNS.len()]
    }

    /// Takes in one tick of its player: an attack of its own just guarded, or a hit just
    /// taken, is an answer, and enough of them bring the next pattern on.
    pub fn watch_answers(&mut self, me: &Player) {
        let guarded = me.cells[cell::MOVE_GUARDED] != 0;
        // A player in a guard state was not beaten.
        let hit = me.move_type() == MoveType::BeingHit && !is_common_guard_state(me.state_number());
        self.take_in_answers(guarded, hit);
    }

    fn take_in_answers(&mut self, guarded: bool, hit: bool) {
        let answered = (guarded && !self.was_guarded) || (hit && !self.was_hit);
        self.was_guarded = guarded;
        self.was_hit = hit;
        self.answers += answered as u8;
        if self.answers >= ANSWERS_BEFORE_A_CHANGE {
            self.answers = 0;
            self.pattern = (self.pattern + 1) % PATTERNS.len() as u8;
            self.phase = Phase::Ready;
            self.follow = None;
        }
    }
}

impl CatalogPlay {
    /// When the move being entered is the first part of a string and its player is seen in
    /// its state, starts on what follows it: the buttons go in while the first part runs.
    pub(super) fn follow_the_lead_in(&mut self, me: &Player, mine: &MoveCatalog) {
        let Some(follow) = self.harassment.follow else {
            return;
        };
        let lead_in_state = mine.moves().get(follow.after as usize).map(|profile| profile.state);
        if self.entry.has_pressed() && lead_in_state == Some(me.state_number()) {
            self.harassment.follow = None;
            self.entry.start(follow.index);
        }
    }

    /// Of `fired`, the one that fits where the opponent stands: of those that reach it, the
    /// one that reaches least far, and when none does, the one that reaches farthest. Many
    /// characters fire things that land at one distance, a different one for each button.
    fn fitting(scene: &Scene, fired: impl Iterator<Item = PickedMove>) -> Option<PickedMove> {
        let mut nearest_that_reaches: Option<(i32, PickedMove)> = None;
        let mut farthest: Option<(i32, PickedMove)> = None;
        // Of two that reach as far, the one written first stays.
        for picked in fired {
            let far = HitSpan::of(scene.mine, picked).far;
            let reaches = scene.distance <= far as f64 + scene.their_front;
            if reaches && nearest_that_reaches.is_none_or(|(least, _)| far < least) {
                nearest_that_reaches = Some((far, picked));
            }
            if farthest.is_none_or(|(most, _)| far > most) {
                farthest = Some((far, picked));
            }
        }
        nearest_that_reaches.or(farthest).map(|(_, picked)| picked)
    }

    /// What the character fires by itself that fits where the opponent stands, of what works
    /// and it has the power for.
    fn fired_now(&self, scene: &Scene) -> Option<PickedMove> {
        let power = scene.me.power();
        let affordable = self
            .working(&self.picks.ranged)
            .filter(|picked| power >= picked.power_cost);
        Self::fitting(scene, affordable)
    }

    /// The string of the character's whose end fits where the opponent stands, of those
    /// whose two parts work and whose end it has the power for.
    fn string_now(&self, scene: &Scene) -> Option<FiredString> {
        let works = |string: &&FiredString| {
            !self.given_up.has(string.lead_in.index)
                && !self.given_up.has(string.fired.index)
                && scene.me.power() >= string.fired.power_cost
        };
        let strings = || self.harassment.picks.strings.iter().flatten().filter(works);
        let fired = Self::fitting(scene, strings().map(|string| string.fired))?;
        strings().copied().find(|string| string.fired.index == fired.index)
    }

    /// The strike on the ground that reaches farthest.
    pub(super) fn far_attack(&self) -> Option<PickedMove> {
        self.working(&self.picks.longest).next()
    }

    /// Whether `picked` reaches from a little inside its reach, where the script that repeats
    /// an attack stands.
    fn reaches_from_inside(scene: &Scene, picked: PickedMove) -> bool {
        scene.distance <= picked.reach as f64 + scene.their_front - REPEAT_INSIDE * scene.unit
    }

    /// Gives ground for one more tick when there are ticks of it left and room behind, and
    /// says so.
    fn backs_off(&mut self, scene: &Scene) -> Option<ButtonSet> {
        let Phase::Backing { ticks_left } = self.harassment.phase else {
            return None;
        };
        if ticks_left == 0 || scene.cornered {
            self.harassment.phase = Phase::Ready;
            return None;
        }
        self.harassment.phase = Phase::Backing {
            ticks_left: ticks_left - 1,
        };
        Some(ButtonSet::EMPTY.with(scene.away))
    }

    /// Fires from far and backs off. With `bait`, it shows the first part and follows it
    /// only when the draw says so.
    pub(super) fn harass_from_far(&mut self, scene: &Scene, mut bait: Option<&mut Random>) -> ButtonSet {
        if scene.in_the_air || !scene.free {
            return ButtonSet::EMPTY;
        }
        // The lead-in is over: whatever was to follow it and didn't, doesn't.
        self.harassment.follow = None;
        let back_off = Phase::Backing {
            ticks_left: BACK_OFF_TICKS,
        };
        let string = self.string_now(scene);
        let fired = string.map(|string| string.fired).or(self.fired_now(scene));
        let Some(main) = fired.or(self.far_attack()) else {
            // Nothing to harass with: all that is left of it is giving ground.
            return ButtonSet::EMPTY.with(scene.away);
        };
        if let Phase::Told { follows } = self.harassment.phase {
            self.harassment.phase = back_off;
            if follows {
                return self.start_move(scene, main);
            }
        }
        // It does its thing from where that lands on the opponent. What is fired is fired
        // from as far as it goes, so ground is given no farther than that; a strike is made
        // from inside its reach, and ground is given all the same, to come in again.
        let lands_within = HitSpan::of(scene.mine, main).far as f64 + scene.their_front - REPEAT_INSIDE * scene.unit;
        if fired.is_none() || scene.distance < lands_within {
            if let Some(held) = self.backs_off(scene) {
                return held;
            }
        }
        self.harassment.phase = Phase::Ready;
        if scene.distance > lands_within {
            return ButtonSet::EMPTY.with(scene.toward);
        }
        let baits = bait.is_some();
        let mut follows = || match &mut bait {
            Some(random) => random.new_int(1, BAIT_FOLLOWS_ONE_IN) == 1,
            None => true,
        };
        if let Some(string) = string {
            if follows() {
                self.harassment.follow = Some(FollowUp {
                    after: string.lead_in.index,
                    index: string.fired.index,
                });
            }
            self.harassment.phase = back_off;
            return self.start_move(scene, string.lead_in);
        }
        // Without a string, what a bait shows first is another, quicker strike.
        let tell = self.poke().filter(|tell| baits && tell.index != main.index);
        match tell {
            Some(tell) => {
                self.harassment.phase = Phase::Told { follows: follows() };
                self.start_move(scene, tell)
            }
            None => {
                self.harassment.phase = back_off;
                if follows() {
                    self.start_move(scene, main)
                } else {
                    ButtonSet::EMPTY.with(scene.away)
                }
            }
        }
    }

    /// Enters the move that carries its player farthest forward from as far as that goes,
    /// strikes as it arrives, and gives ground to do it again. Nothing for a character with
    /// no such move: whoever asks jumps in instead.
    pub(super) fn lands_on_you(&mut self, scene: &Scene) -> Option<ButtonSet> {
        let carries = |carrying: &CarryingMove| {
            !self.given_up.has(carrying.index) && carrying.carries as f64 >= LEAST_CARRY * scene.unit
        };
        let carrying = self.harassment.picks.carrying.filter(carries)?;
        if scene.in_the_air || !scene.free {
            return Some(ButtonSet::EMPTY);
        }
        let poke = self.poke();
        if self.harassment.phase == Phase::Arriving {
            self.harassment.phase = Phase::Backing {
                ticks_left: BACK_OFF_TICKS,
            };
            if let Some(poke) = poke.filter(|poke| scene.reaches(*poke)) {
                return Some(self.start_move(scene, poke));
            }
        }
        if let Some(held) = self.backs_off(scene) {
            return Some(held);
        }
        self.harassment.phase = Phase::Ready;
        let strikes_from = poke.map_or(0, |poke| poke.reach) as f64 + scene.their_front;
        if scene.distance > carrying.carries as f64 + strikes_from {
            return Some(ButtonSet::EMPTY.with(scene.toward));
        }
        self.harassment.phase = Phase::Arriving;
        let picked = PickedMove {
            index: carrying.index,
            ..PickedMove::default()
        };
        Some(self.start_move(scene, picked))
    }

    /// Fires what fits where the opponent stands from wherever it is, gives ground for a while,
    /// and fires again: it never comes nearer to fire. With nothing to fire, or no power for
    /// it, it gives ground.
    pub(super) fn shot_and_retreat(&mut self, scene: &Scene) -> ButtonSet {
        if scene.in_the_air || !scene.free {
            return ButtonSet::EMPTY;
        }
        if let Some(held) = self.backs_off(scene) {
            return held;
        }
        let Some(fired) = self.fired_now(scene) else {
            return ButtonSet::EMPTY.with(scene.away);
        };
        self.harassment.phase = Phase::Backing {
            ticks_left: BACK_OFF_TICKS,
        };
        self.start_move(scene, fired)
    }

    /// Relocates past its opponent with the quickest move that does, as soon as it may,
    /// strikes as it lands with the quickest attack that reaches, gives ground, and does it
    /// again. It relocates from nearer than the move carries it, so that it ends up behind
    /// its opponent, and comes in from farther. Without the power it strikes when near, and
    /// from far fires, or comes in, which gets it power. Nothing for a character with no move
    /// that relocates: whoever asks presses on instead.
    pub(super) fn teleport_then_strike(&mut self, scene: &Scene) -> Option<ButtonSet> {
        let relocating = self
            .harassment
            .picks
            .relocating
            .into_iter()
            .flatten()
            .find(|relocating| {
                !self.given_up.has(relocating.index) && relocating.carries as f64 >= LEAST_RELOCATION * scene.unit
            })?;
        if scene.in_the_air || !scene.free {
            return Some(ButtonSet::EMPTY);
        }
        let poke = self.poke().or(self.far_attack());
        let back_off = Phase::Backing {
            ticks_left: BACK_OFF_TICKS,
        };
        if self.harassment.phase == Phase::Arriving {
            self.harassment.phase = back_off;
            if let Some(poke) = poke.filter(|poke| scene.reaches(*poke)) {
                return Some(self.start_move(scene, poke));
            }
        }
        if let Some(held) = self.backs_off(scene) {
            return Some(held);
        }
        self.harassment.phase = Phase::Ready;
        if scene.me.power() >= relocating.power_cost {
            if scene.distance + scene.their_front > relocating.carries as f64 {
                return Some(ButtonSet::EMPTY.with(scene.toward));
            }
            self.harassment.phase = Phase::Arriving;
            let picked = PickedMove {
                index: relocating.index,
                power_cost: relocating.power_cost,
                ..PickedMove::default()
            };
            return Some(self.start_move(scene, picked));
        }
        if let Some(poke) = poke.filter(|poke| scene.reaches(*poke)) {
            self.harassment.phase = back_off;
            return Some(self.start_move(scene, poke));
        }
        // What it fires gets it the power, as it gets anyone power.
        Some(match self.fired_now(scene) {
            Some(fired) => self.start_move(scene, fired),
            None => ButtonSet::EMPTY.with(scene.toward),
        })
    }

    /// Makes one move, the same one, every `every` ticks of its script, which is at `ticks`:
    /// of what the character fires at no cost, what reaches farthest, or without anything
    /// fired its longest strike. In between it gets to where that move lands on its opponent.
    pub(super) fn every_so_often(&mut self, scene: &Scene, ticks: u32, every: u32) -> ButtonSet {
        if scene.in_the_air || !scene.free {
            return ButtonSet::EMPTY;
        }
        let farthest = |picked: &PickedMove| (-HitSpan::of(scene.mine, *picked).far, picked.index);
        // One that costs nothing, so that it is there to make every time.
        let free_of_cost = self.working(&self.picks.ranged).filter(|picked| picked.power_cost == 0);
        let fired = free_of_cost.min_by_key(farthest);
        let Some(single) = fired.or(self.far_attack()) else {
            return ButtonSet::EMPTY;
        };
        let span = HitSpan::of(scene.mine, single);
        let inside = REPEAT_INSIDE * scene.unit;
        if scene.distance > span.far as f64 + scene.their_front - inside {
            return ButtonSet::EMPTY.with(scene.toward);
        }
        // Something that lands at one distance flies over someone nearer than that.
        if fired.is_some() && scene.distance + scene.their_front < span.near as f64 && !scene.cornered {
            return ButtonSet::EMPTY.with(scene.away);
        }
        if ticks < self.harassment.next_at || scene.me.power() < single.power_cost {
            return ButtonSet::EMPTY;
        }
        self.harassment.next_at = ticks.saturating_add(every);
        self.start_move(scene, single)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_script_that_changes_goes_on_to_the_next_pattern_at_the_third_answer() {
        let mut play = HarassmentPlay::default();
        assert_eq!(play.pattern(), Pattern::Repeat);
        // One attack guarded for several ticks is one answer, and so is one string of hits.
        for _ in 0..10 {
            play.take_in_answers(true, false);
        }
        play.take_in_answers(false, false);
        for _ in 0..10 {
            play.take_in_answers(false, true);
        }
        play.take_in_answers(false, false);
        assert_eq!(play.pattern(), Pattern::Repeat, "two answers are not three");
        play.take_in_answers(true, false);
        assert_eq!(play.pattern(), Pattern::JumpIns);
        // And round again after as many more for each.
        for _ in 0..2 * ANSWERS_BEFORE_A_CHANGE {
            play.take_in_answers(false, false);
            play.take_in_answers(false, true);
        }
        assert_eq!(play.pattern(), Pattern::Repeat);
    }

    #[test]
    fn what_a_round_was_in_the_middle_of_is_not_carried_into_the_next() {
        let mut play = HarassmentPlay {
            phase: Phase::Told { follows: true },
            follow: Some(FollowUp { after: 1, index: 2 }),
            next_at: 300,
            ..HarassmentPlay::default()
        };
        play.take_in_answers(true, false);
        let next = play.between_rounds();
        assert_eq!(next.phase, Phase::Ready);
        assert_eq!(next.follow, None);
        assert_eq!((next.next_at, next.answers), (300, 1), "what it keeps count of stays");
    }

    #[test]
    fn a_character_with_nothing_to_enter_has_no_string_and_nothing_that_carries_it() {
        let picks = HarassmentPicks::of(&MoveCatalog::empty());
        assert_eq!(picks, HarassmentPicks::default());
        assert!(picks.strings.iter().all(Option::is_none) && picks.carrying.is_none());
        assert!(picks.relocating.iter().all(Option::is_none));
    }
}
