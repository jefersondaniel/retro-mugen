//! [`ComputerSeats`]: the computer players of a fight, what each is shown, and the buttons each
//! holds.
//!
//! This is the whole of what passes between a fight and the computer. A fight shows a computer
//! player a [`Sight`] made here, of what the screen shows and of its own player, and gets
//! buttons back, which go where a person's go. The computer is shown no buttons, commands,
//! variables or random numbers, so it can't read them, and it changes nothing in the fight but
//! what its buttons do.
//!
//! Of its own player it is also told which of its character's measured modes it is in, which
//! is worked out here from that player's own state and variables: someone playing a character
//! knows that it flies or that it has transformed. Of the opponent it is shown the state it
//! is in and nothing of its variables, so a mode of the opponent's is known only where a
//! state tells it.
//!
//! Of a pause that freezes the fight it is shown what the screen showed of the last tick: that
//! the fight was frozen, and whether its own player was held, which the seat tells from what
//! that player had left of moving in each kind of pause as the tick began. Never how long the
//! pause lasts, nor how long anyone may move in it.
//!
//! Each enemy has a name the computer can only compare ([`EnemyIdentity`]): the slot of its
//! root player, which the seats know and the computer isn't told, with how many members of
//! its team came into that slot before it. A computer player is shown every root player of
//! the other side on every tick, each under its name, and told which of them the fight has
//! its own player facing, which changes with whoever is nearest: what it keeps of one enemy
//! goes on while it faces another.
//!
//! How each of the other side's players is seen, so that what one does counts once:
//!
//! - A root player is a body among the enemies, faced or not, and is never among the
//!   hazards while it is. What it hits with is read off its body by whoever faces its
//!   partner.
//! - What flies and the helpers that attack are hazards: the nearest to the seat's own
//!   player, chosen for each seat by itself. Two seats of one side don't share a list. A
//!   helper attacks only while the states it runs can make a hit or lead to one, or make a
//!   helper that can, as its character's files say: one that can only push is no hazard, and
//!   one that only makes a helper that can is one whose own boxes hit nothing.
//! - A helper that fights as a player does can be the one the fight has a player facing.
//!   It is then shown as the body in its root player's place among the enemies, marked as
//!   standing in, and is never an enemy: it has no name and no record of its own, and what
//!   is kept of it is kept as its root player's. For as long as it stands in, its root
//!   player has no body among the enemies, and is a hazard while it attacks. A helper that
//!   isn't faced is a hazard while it attacks, as any helper is.
//!
//! What a computer player learned of a character a person plays is kept past the fight
//! ([`HabitsOfPeople`]): the seats take it from a player whose enemy leaves the fight, hand
//! a player what is known of the character of an enemy that comes in, and give all of it
//! back when the fight is over. With two people on one character in a fight, nothing kept
//! by character says which of them it is of: for that character nothing is handed in and
//! nothing is taken back, and what each seat learns of each of them stays apart in the
//! fight, under each one's name.

use std::ops::Deref;

use mugen_animations::{CollisionBox, ElementBoxes};
use mugen_characters::{CountTestsHeld, MoveCatalog, RoleTestsHeld, MOST_COUNT_TESTS};
use mugen_expressions::{cell, ConstKey, MoveType};
use mugen_geometry::{
    truncate_f32_to_i16, truncate_f32_to_i32, truncate_f64_to_i16, truncate_f64_to_i32, GameVector, IVec2,
};
use mugen_input::ButtonSet;
use mugen_random::Random;
use mugen_states::{Counted, OwnVariable, VariableKind};

use mugen_fight::{
    other_side, screen_limits, ButtonSource, Controller, DummyControl, FightData, FightState, Player, ProjectilePhase,
    StateHasher, LOWEST_AI_LEVEL, MOST_ROOT_PLAYERS, SIDE_COUNT,
};

use crate::fight_readings::{least_power_shown, ExplodReadings, PausesRunIn, PlayerReadings, ProjectileReadings};
use crate::{
    thousandths_of, Area, BodySight, BodySize, BriefedCatalog, CharacterBriefs, ComputerPlayer, EnemyBody,
    EnemyIdentity, EnemySight, Freeze, HabitsOfPeople, Hazard, HazardIdentity, HazardSource, MarkersOut, Motion,
    OwnAttack, OwnSight, OwnSpeeds, OwnThing, Policy, ReadingAhead, RestRule, Sight, Spot, WeighedDecision,
    ENEMIES_SEEN, HAZARDS_SEEN, MOST_POWER_SEEN, MOTION_FRACTION, OUT_UNTIL_REMOVED, OWN_THINGS_SEEN, WHOLE_LIFE,
};

const WALK_FORWARD: ConstKey = ConstKey::named("velocity.walk.fwd.x");
const WALK_BACK: ConstKey = ConstKey::named("velocity.walk.back.x");
const JUMP_FORWARD: ConstKey = ConstKey::named("velocity.jump.fwd.x");

/// What a hazard's name is made of: what kind of thing it is, the room it holds among the
/// fight's, and the tick it came into the fight on, each in bits of its own, so that two
/// things never share a name while both can be remembered. A computer player is given the
/// whole as one number it can only compare.
#[derive(Clone, Copy)]
enum NamedHazard {
    /// A projectile, by its root player's slot and its place in that player's room.
    Projectile = 1,
    /// A helper, by its slot.
    Helper = 2,
    /// A root player, by its slot, with how many members of its team held it before.
    Root = 3,
}

/// How many bits of a hazard's name say when it came: ticks wrap after about four and a half
/// hours of fighting, and two things that far apart are never both remembered.
const NAME_BORN_BITS: u32 = 20;
/// How many bits say which room it holds, below the two that say what kind of thing it is.
const NAME_ROOM_BITS: u32 = 10;
/// How many of those are a projectile's place in its player's room, the rest being the
/// player's slot.
const NAME_PLACE_BITS: u32 = 8;

/// The name of the `kind` of hazard in `room` that came into the fight on tick `born`. No
/// name, for a room past what a name has bits for: it is left unnamed rather than given a
/// name another could have.
fn hazard_name(kind: NamedHazard, room: usize, born: u32) -> HazardIdentity {
    if room >= 1 << NAME_ROOM_BITS {
        return HazardIdentity::NONE;
    }
    let when = born & ((1 << NAME_BORN_BITS) - 1);
    HazardIdentity::new((kind as u32) << (NAME_ROOM_BITS + NAME_BORN_BITS) | (room as u32) << NAME_BORN_BITS | when)
}

/// The room of a projectile among the fight's: its root player's `slot`, and its `place` in
/// that player's room. Past every room a name can say, for a place it has no bits for.
fn projectile_room(slot: usize, place: u16) -> usize {
    if place as usize >= 1 << NAME_PLACE_BITS {
        return usize::MAX;
    }
    slot << NAME_PLACE_BITS | place as usize
}

/// What a seat last showed its player of one enemy.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct ShownEnemy {
    /// The enemy's name. Nobody's, where no enemy was shown.
    identity: EnemyIdentity,
    /// The slot of its root player.
    root: u16,
    /// The slot of the body shown for it, its own or that of a helper standing in for it,
    /// and that body's life, which is how what a tick took off it is told.
    body: u16,
    life: i32,
    /// Whether a person plays it, and whether another person of the fight plays the same
    /// character: what is learned of it then stays in the fight.
    person: bool,
    shares_its_character: bool,
}

/// The computer player of one root player, and what it was last shown of the life bars, which
/// is how what a tick took is told.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ComputerSeat {
    /// The root player's slot.
    pub slot: u8,
    pub player: ComputerPlayer,
    life: i32,
    /// How a hit that reached its player since it was last shown is told: for how many
    /// ticks more it was shaking from a hit then, since a shake only ever counts down, and
    /// what the attacks that had reached it by then came to ([`attacks_reached`]).
    shake: i32,
    reached: u32,
    /// The slot of the body the fight had its player facing on the last tick.
    opponent: Option<u16>,
    /// What it was last shown of each enemy.
    shown: [ShownEnemy; ENEMIES_SEEN],
    /// The kinds of pause its player would have run in as the last tick began, which is how
    /// whether a pause in force then held it is told ([`PausesRunIn::held_by`]). Its player is
    /// shown only that it was held, never for how long it may move.
    runs_in_pauses: PausesRunIn,
}

impl ComputerSeat {
    /// A computer player for the root player in `slot`, at `level`, drawing its random numbers
    /// from `seed`.
    pub fn new(slot: usize, level: i32, policy: Policy, seed: i32) -> Self {
        Self {
            slot: slot as u8,
            player: ComputerPlayer::new(level, policy, seed),
            life: 0,
            shake: 0,
            reached: 0,
            opponent: None,
            shown: [ShownEnemy::default(); ENEMIES_SEEN],
            runs_in_pauses: PausesRunIn::default(),
        }
    }

    /// What its computer player holds for its root player on this tick, shown `fight` as it is
    /// now, with `briefs`, those of the characters of `data`. A seat the fight's own
    /// [`ComputerSeats`] keep is asked this as the tick begins; one kept outside plays the same
    /// way with a person's buttons, as a stand-in for one. It only acts while the round is
    /// `fighting`.
    pub fn hold(
        &mut self,
        fight: &FightState,
        data: &FightData,
        briefs: &CharacterBriefs,
        fighting: bool,
    ) -> ButtonSet {
        SeenFight(fight).seat_holds(data, briefs, self, fighting)
    }

    /// For whoever checks what a computer player is shown, which no game does: the sight it
    /// would be shown of `fight` as it is now.
    pub fn sees(&self, fight: &FightState, data: &FightData) -> Sight {
        SeenFight(fight).seat_sees(data, self)
    }

    /// The slot of the root player its computer player knows as `enemy`, as of the last tick
    /// it was shown: for whoever keeps a record, since the player itself is told no slots.
    pub fn enemy_slot(&self, enemy: EnemyIdentity) -> Option<usize> {
        self.shown
            .iter()
            .find(|shown| enemy.is_someone() && shown.identity == enemy)
            .map(|shown| shown.root as usize)
    }

    /// Folds everything the seat holds into numbers, its computer player's own among them,
    /// for telling two fights apart: two seats that fold the same show their players the
    /// same from here, and their players play the same.
    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        fold(self.slot as u32);
        self.player.fold(&mut fold);
        // What tells its player what a tick took and whether a hit reached it.
        fold(self.life as u32);
        fold(self.shake as u32);
        fold(self.reached);
        fold(self.opponent.map_or(0, |slot| slot as u32 + 1));
        fold(self.runs_in_pauses.pause as u32 | (self.runs_in_pauses.super_pause as u32) << 1);
        for shown in &self.shown {
            shown.identity.fold(&mut fold);
            fold(shown.root as u32 | (shown.body as u32) << 16);
            fold(shown.life as u32);
            fold(shown.person as u32 | (shown.shares_its_character as u32) << 1);
        }
    }

    /// The habits its player holds of people whose character nobody else of the fight
    /// plays, which is what can be kept by character past the fight: it learns, and a person
    /// played the enemy when it was last shown.
    fn learned_of_people(&self) -> impl Iterator<Item = crate::OpponentHabits> + '_ {
        let learns = self.player.policy().learns();
        self.shown
            .iter()
            .filter(move |shown| learns && shown.person && !shown.shares_its_character)
            .filter_map(|shown| self.player.habits_of(shown.identity))
    }
}

/// The computer players of a fight: one for each root player the computer can come to play.
/// A fight between people has none, and saves none.
#[derive(PartialEq, Eq, Debug, Default)]
pub struct ComputerSeats {
    seats: Vec<ComputerSeat>,
    /// What is known of the characters people play, from the fights before this one and from
    /// the players of this one that went on to meet another character.
    habits_of_people: HabitsOfPeople,
}

impl Clone for ComputerSeats {
    fn clone(&self) -> Self {
        Self {
            seats: self.seats.clone(),
            habits_of_people: self.habits_of_people,
        }
    }

    /// Over an older copy of the same fight, which has the room: nothing is allocated.
    fn clone_from(&mut self, source: &Self) {
        self.seats.clone_from(&source.seats);
        self.habits_of_people = source.habits_of_people;
    }
}

impl ComputerSeats {
    /// A seat for each root player of `data` the computer plays or can come to play: one it
    /// plays from the start, one of a team with a member it plays, and `dummy_slot`, training's
    /// dummy. Each draws its own random numbers, started from `random` without moving it.
    pub fn for_fight(data: &FightData, random: Random, policy: Policy, dummy_slot: Option<usize>) -> Self {
        let teams = &data.teams;
        let mut seeds = random;
        let mut seats = Vec::new();
        for (slot, root) in teams.roots().iter().enumerate().take(MOST_ROOT_PLAYERS) {
            // Drawn for every root, so that a seat's numbers don't depend on who else has one.
            let seed = seeds.random();
            let level_of = |controller: Controller| match controller {
                Controller::Computer { level } => Some(level),
                Controller::Person { .. } => None,
            };
            let members = (0..teams.member_count(root.side)).map(|index| teams.member(root.side, index));
            let level = level_of(root.controller)
                .or_else(|| members.filter_map(|member| level_of(member.controller)).next())
                .or_else(|| teams.is_endless(root.side).then_some(LOWEST_AI_LEVEL))
                .or_else(|| (dummy_slot == Some(slot)).then_some(LOWEST_AI_LEVEL));
            if let Some(level) = level {
                seats.push(ComputerSeat::new(slot, level, policy, seed));
            }
        }
        Self {
            seats,
            habits_of_people: HabitsOfPeople::default(),
        }
    }

    /// The seats of `fight` as it starts, with the rules it was given: one for each root player
    /// the computer plays or can come to play, training's dummy among them, drawing their
    /// random numbers from where the fight's start.
    pub fn for_state(fight: &FightState, data: &FightData, policy: Policy) -> Self {
        let dummy_slot = fight.training.map(|training| training.dummy_slot);
        Self::for_fight(data, fight.random, policy, dummy_slot)
    }

    /// The same seats, before the fight starts, knowing `habits` of the characters people
    /// play: what the computer players of the fights before learned of them.
    pub fn knowing(mut self, habits: HabitsOfPeople) -> Self {
        self.habits_of_people = habits;
        self
    }

    /// What is known of the characters people play, as the fight stands: what the seats were
    /// handed, and what their players have learned since of the people they watch. Of two
    /// that watch the same person, the one in the higher slot is believed. Of a character two
    /// people of the fight play nothing is taken: what was known of it before stays as it
    /// was.
    pub fn habits_of_people(&self) -> HabitsOfPeople {
        let mut habits = self.habits_of_people;
        for seat in &self.seats {
            for learned in seat.learned_of_people() {
                habits.keep(learned);
            }
        }
        habits
    }

    /// Every seat, in the order of their slots.
    pub fn seats(&self) -> &[ComputerSeat] {
        &self.seats
    }

    /// Folds all the computer keeps of a fight into numbers, for telling two fights apart:
    /// every seat with its player, and what is known of the characters people play. Nothing,
    /// for a fight between people of whom nothing is known.
    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        for seat in &self.seats {
            seat.fold(&mut fold);
        }
        self.habits_of_people.fold(&mut fold);
    }

    /// A hash of what [`fold`](Self::fold) gives, after how many seats there are, the same on
    /// every target: what an online match hashes with the fight's
    /// [`digest`](mugen_fight::FightState::digest) when the computer plays a seat. It allocates
    /// nothing.
    pub fn digest(&self) -> u64 {
        let mut hasher = StateHasher::new();
        hasher.write_word(self.seats.len() as u64);
        self.fold(|value| hasher.write_word(u64::from(value)));
        hasher.finish()
    }

    /// Makes the computer player of the root player in `slot` one that learns or one that
    /// doesn't, before the fight starts: whoever measures what learning is worth sets the two
    /// sides apart.
    pub fn set_policy(&mut self, slot: usize, policy: Policy) {
        if let Some(seat) = self.seats.iter_mut().find(|seat| seat.slot as usize == slot) {
            seat.player = seat.player.with_policy(policy);
        }
    }

    /// For whoever measures what modes are worth, which no game does: makes the computer
    /// player of the root player in `slot` play as if its character had no modes, or with
    /// them again.
    pub fn set_ignores_modes(&mut self, slot: usize, ignores: bool) {
        if let Some(seat) = self.seats.iter_mut().find(|seat| seat.slot as usize == slot) {
            seat.player = seat.player.ignoring_modes(ignores);
        }
    }

    /// For whoever measures what resting attacks costs and mends, which no game does: makes
    /// the computer player of the root player in `slot` play by `rule`.
    pub fn set_rest_rule(&mut self, slot: usize, rule: RestRule) {
        if let Some(seat) = self.seats.iter_mut().find(|seat| seat.slot as usize == slot) {
            seat.player = seat.player.resting_by(rule);
        }
    }

    /// The computer player of the root player in `slot`, when it has one.
    pub fn player(&self, slot: usize) -> Option<&ComputerPlayer> {
        self.seats
            .iter()
            .find(|seat| seat.slot as usize == slot)
            .map(|seat| &seat.player)
    }

    /// For whoever measures the planner, which no game does: makes the computer player of the
    /// root player in `slot` start the candidate at `place`, best first, at its next decision
    /// instead of its own pick, once (see [`ComputerPlayer::start_instead`]).
    pub fn start_instead(&mut self, slot: usize, place: u8) {
        if let Some(seat) = self.seats.iter_mut().find(|seat| seat.slot as usize == slot) {
            seat.player.start_instead(place);
        }
    }

    /// For whoever measures the planner, which no game does: what the computer player of the
    /// root player in `slot` would weigh and start on the next tick, shown `fight` as it is
    /// now. `None` when that tick decides nothing: the computer doesn't play the slot, the
    /// tick is held back, the round isn't being fought, or the player is carrying something
    /// out. `briefs` are those of the characters of `data`. Nothing changes.
    pub fn decision_ahead(
        &self,
        fight: &FightState,
        data: &FightData,
        briefs: &CharacterBriefs,
        slot: usize,
    ) -> Option<WeighedDecision> {
        let seat = self.seats.iter().find(|seat| seat.slot as usize == slot)?;
        SeenFight(fight).decision_ahead(data, briefs, seat)
    }

    /// For whoever measures what a computer player reads, which no game does: what the computer
    /// player of the root player in `slot` would make of the enemy it faces on the next tick,
    /// shown `fight` as it is now ([`ReadingAhead`]), whether that tick decides anything or not.
    /// `None` when the computer doesn't play the slot, the tick is held back, or it saw nothing
    /// of that enemy that late. Nothing changes.
    pub fn reading_ahead(
        &self,
        fight: &FightState,
        data: &FightData,
        briefs: &CharacterBriefs,
        slot: usize,
    ) -> Option<ReadingAhead> {
        let seat = self.seats.iter().find(|seat| seat.slot as usize == slot)?;
        SeenFight(fight).reading_ahead(data, briefs, seat)
    }

    /// The seats, lent `briefs`, those of the characters of the fight they are asked to play:
    /// the fight's [`ButtonSource`] for a tick. The briefs are lent as the fight's data is, and
    /// never kept: what a rollback saves of the seats holds none.
    pub fn lent<'a>(&'a mut self, briefs: &'a CharacterBriefs) -> LentSeats<'a> {
        LentSeats { seats: self, briefs }
    }

    /// The same seats before the match starts, knowing `habits` of the characters people play,
    /// from the fights before: whichever of them meets such a character starts from what was
    /// learned of it. What was learned of a character no person plays in this match is let
    /// go: someone who chose another character starts afresh.
    pub fn knowing_people_of(self, data: FightData, mut habits: HabitsOfPeople) -> Self {
        let teams = &data.teams;
        let digest_of = |character: usize| data.characters.get(character).moves.digest();
        let is_a_person = |controller: Controller| matches!(controller, Controller::Person { .. });
        habits.only_of(|digest| {
            let mut roots = teams.roots().iter();
            let mut members = (0..SIDE_COUNT)
                .flat_map(|side| (0..teams.member_count(side)).map(move |index| teams.member(side, index)));
            roots.any(|root| is_a_person(root.controller) && digest_of(root.character) == digest)
                || members.any(|member| is_a_person(member.controller) && digest_of(member.character) == digest)
        });
        self.knowing(habits)
    }
}

/// The name the computer players of the other side know the root player in `slot` by, as
/// `fight` stands: see [`EnemyIdentity`].
pub fn enemy_identity(fight: &FightState, data: &FightData, slot: usize) -> EnemyIdentity {
    SeenFight(fight).enemy_identity(data, slot)
}

/// A fight's computer seats with the briefs of its characters, for a tick
/// ([`ComputerSeats::lent`]).
pub struct LentSeats<'a> {
    seats: &'a mut ComputerSeats,
    briefs: &'a CharacterBriefs,
}

/// The computer holds, for each root player it plays on this tick, what its seat's player
/// holds. It only acts while the round is fought: in intros and once the round is decided it
/// watches and holds nothing, and a character's own code plays its intro and win pose.
impl ButtonSource for LentSeats<'_> {
    fn hold(&mut self, fight: &FightState, data: &FightData, by_root: &mut [ButtonSet; MOST_ROOT_PLAYERS]) {
        if self.seats.seats.is_empty() {
            return;
        }
        SeenFight(fight).computers_hold(data, self.briefs, self.seats, by_root);
    }
}

/// The fight as the seats look at it on a tick: what each is shown is worked out here, from the
/// fight as it stands, which nothing here changes.
#[derive(Clone, Copy)]
struct SeenFight<'a>(&'a FightState);

impl Deref for SeenFight<'_> {
    type Target = FightState;

    fn deref(&self) -> &FightState {
        self.0
    }
}

impl SeenFight<'_> {
    /// Puts into `by_root` what `computers` hold for each root player they play on this tick.
    ///
    /// Out of line, so that fights between people don't carry its code through their ticks.
    #[inline(never)]
    fn computers_hold(
        self,
        data: &FightData,
        briefs: &CharacterBriefs,
        computers: &mut ComputerSeats,
        by_root: &mut [ButtonSet; MOST_ROOT_PLAYERS],
    ) {
        let fighting = self.is_fought();
        let ComputerSeats {
            seats,
            habits_of_people,
        } = computers;
        for seat in seats.iter_mut() {
            let slot = seat.slot as usize;
            if let Some(level) = self.computer_level(slot) {
                seat.player.set_level(level, briefs);
                self.carry_habits(data, seat, habits_of_people);
                by_root[slot] = self.seat_holds(data, briefs, seat, fighting);
            }
        }
    }

    /// The root players `slot`'s computer is shown as its enemies: those of the other side
    /// that are in the fight, in the order of their slots.
    fn enemy_roots(&self, slot: usize) -> [Option<usize>; ENEMIES_SEEN] {
        let side = other_side(self.players[slot].side);
        let mut roots = [None; ENEMIES_SEEN];
        let in_the_fight = (0..self.players.root_count())
            .filter(|root| self.players[*root].in_use && self.players[*root].side == side);
        for (place, root) in roots.iter_mut().zip(in_the_fight) {
            *place = Some(root);
        }
        roots
    }

    /// Whether a person plays the root player in `root`, and whether another person of the
    /// fight plays the same character: what a computer learns of one of two people on one
    /// character says nothing of that character past the fight.
    fn person_in(&self, data: &FightData, root: usize) -> (bool, bool) {
        let is_a_person = |slot: usize| matches!(self.players[slot].controller, Controller::Person { .. });
        if !is_a_person(root) {
            return (false, false);
        }
        let digest = |slot: usize| data.characters.get(self.players[slot].character).moves.digest();
        let shared = (0..self.players.root_count()).any(|other| {
            other != root && self.players[other].in_use && is_a_person(other) && digest(other) == digest(root)
        });
        (true, shared)
    }

    /// On a tick an enemy of `seat`'s computer player leaves the fight or comes into it, the
    /// first tick of a fight too: keeps what the player learned of the one that leaves, when
    /// a person played it, and hands it what is known of the character of the one that comes
    /// in, when a person plays it. Neither is done for a character two people of the fight
    /// play. On every other tick, which is nearly all of them, a few names are compared.
    fn carry_habits(&self, data: &FightData, seat: &mut ComputerSeat, habits_of_people: &mut HabitsOfPeople) {
        let roots = self.enemy_roots(seat.slot as usize);
        let names = roots.map(|root| root.map_or(EnemyIdentity::NOBODY, |root| self.enemy_identity(data, root)));
        let same = seat
            .shown
            .iter()
            .all(|shown| !shown.identity.is_someone() || names.contains(&shown.identity))
            && names
                .iter()
                .all(|name| !name.is_someone() || seat.shown.iter().any(|shown| shown.identity == *name));
        if same {
            return;
        }
        for learned in seat
            .shown
            .iter()
            .filter(|shown| shown.identity.is_someone() && !names.contains(&shown.identity))
            .filter(|shown| shown.person && !shown.shares_its_character && seat.player.policy().learns())
            .filter_map(|shown| seat.player.habits_of(shown.identity))
        {
            habits_of_people.keep(learned);
        }
        for (root, name) in roots.iter().zip(names) {
            let Some(root) = root.filter(|_| seat.shown.iter().all(|shown| shown.identity != name)) else {
                continue;
            };
            let met = data.characters.get(self.players[root].character).moves.digest();
            let known = habits_of_people.of_character(met);
            if let (Some(habits), (true, false)) = (known, self.person_in(data, root)) {
                seat.player = seat.player.knowing_habits_of(name, habits);
            }
        }
    }

    /// What the computer player of the root in `slot` is told of its own player: the markers
    /// out that its catalog's press markers name, and its hit pause, put in `markers`, which
    /// holds none. The effects are looked through only for a character whose catalog follows a
    /// press marker: for any other there is nothing to find.
    fn own_markers(&self, slot: usize, mine: &MoveCatalog, markers: &mut MarkersOut) {
        let me = &self.players[slot];
        markers.hit_pause = me.cells[cell::HIT_PAUSE_TIME];
        if mine.press_marker_feeds().is_empty() {
            return;
        }
        for explod in self.explods.iter() {
            if explod.owner_in(&self.players) != Some(slot) || !mine.followed_marker(explod.id) {
                continue;
            }
            let last_read = explod
                .last_read_from_now(markers.hit_pause)
                .unwrap_or(OUT_UNTIL_REMOVED);
            markers.take(explod.id, last_read);
        }
    }

    /// Which of `mine`'s count tests hold of what the root in `slot` has out: its helpers by id,
    /// its helpers' among them, and its projectiles, as `NumHelper`, `NumProj` and `NumProjID`
    /// count them. The players are looked through once, and its projectiles once, for every
    /// test at the same time; nothing at all for a catalog that makes no such test.
    fn own_counts_held(&self, slot: usize, mine: &MoveCatalog) -> CountTestsHeld {
        let tests = mine.count_tests();
        if tests.is_empty() {
            return CountTestsHeld::NONE;
        }
        let me = &self.players[slot];
        let mut counts = [0u32; MOST_COUNT_TESTS];
        let asks_of = |wanted: fn(&Counted) -> bool| tests.iter().any(|test| wanted(&test.counted));
        if asks_of(|counted| matches!(counted, Counted::Helpers { .. })) {
            // Each helper read where it is: copying one out of every player in use costs a copy
            // of its whole record, and the cache lines it lies on, for the two numbers read.
            let helpers = (self.players.in_use()).filter_map(|owned| self.players[owned].helper.as_ref());
            for helper in helpers.filter(|helper| helper.root == slot) {
                for (count, test) in counts.iter_mut().zip(tests) {
                    if let Counted::Helpers { id } = test.counted {
                        *count += (id == 0 || helper.id == id) as u32;
                    }
                }
            }
        }
        if asks_of(|counted| matches!(counted, Counted::ProjectilesOfId { .. })) {
            for projectile in me.projectiles.iter().filter(|projectile| projectile.is_live()) {
                for (count, test) in counts.iter_mut().zip(tests) {
                    if let Counted::ProjectilesOfId { id } = test.counted {
                        *count += (projectile.id == id) as u32;
                    }
                }
            }
        }
        let mut held = CountTestsHeld::NONE;
        for (place, (test, count)) in tests.iter().zip(counts).enumerate() {
            let count = match test.counted {
                Counted::Projectiles => me.cells[cell::PROJECTILE_COUNT].max(0) as u32,
                Counted::Helpers { .. } | Counted::ProjectilesOfId { .. } => count,
            };
            if test.holds(count) {
                held = held.with(place);
            }
        }
        held
    }

    /// What the computer player of `seat` holds for its root player on this tick, shown the
    /// fight as it is now, with `briefs`, those of its characters. It only acts while the round
    /// is `fighting`.
    fn seat_holds(
        &self,
        data: &FightData,
        briefs: &CharacterBriefs,
        seat: &mut ComputerSeat,
        fighting: bool,
    ) -> ButtonSet {
        let slot = seat.slot as usize;
        let me = &self.players[slot];
        let opponent_slot = me.faced_opponent(&self.players);
        let shown = self.shown_enemies(data, seat, opponent_slot);
        let mut sight = self.sight_of(data, seat, opponent_slot, &shown);
        let mine = briefs.lend(me.character, &data.characters.get(me.character).moves);
        self.own_markers(slot, mine.moves, &mut sight.me.markers_out);
        let theirs = self.catalogs_of(data, briefs, &shown, mine);
        let acting = self.seat_acts(slot, fighting);
        // For whoever measures how steady the engine's choice of opponent is: the seat knows
        // the slots, which its player is told nothing of. No decision reads the count.
        let faced = opponent_slot.map(|slot| slot as u16);
        let changed = acting && seat.opponent.is_some() && faced.is_some() && seat.opponent != faced;
        seat.player.counters.opponent_changes += changed as u32;
        let held = seat.player.step(&sight, mine, theirs, acting);
        seat.life = me.life();
        seat.shake = me.get_hit.shake_time;
        seat.reached = attacks_reached(me);
        seat.opponent = faced;
        seat.shown = shown;
        seat.runs_in_pauses = PausesRunIn::with(&me.move_times);
        held.relative_to_facing(me.facing.is_left())
    }

    /// The bodies `seat`'s computer is shown for its enemies on this tick, with the fight
    /// having its player face the one in `opponent_slot`: each root player of the other side
    /// by its own body, or by the helper of its that is faced in its place.
    fn shown_enemies(
        &self,
        data: &FightData,
        seat: &ComputerSeat,
        opponent_slot: Option<usize>,
    ) -> [ShownEnemy; ENEMIES_SEEN] {
        self.enemy_roots(seat.slot as usize).map(|root| {
            let Some(root) = root else {
                return ShownEnemy::default();
            };
            let stands_in = opponent_slot.filter(|faced| *faced != root && self.players.root_slot_of(*faced) == root);
            let body = stands_in.unwrap_or(root);
            let (person, shares_its_character) = self.person_in(data, root);
            ShownEnemy {
                identity: self.enemy_identity(data, root),
                root: root as u16,
                body: body as u16,
                life: self.players[body].life(),
                person,
                shares_its_character,
            }
        })
    }

    /// The catalogs of the characters of the bodies in `shown`, each in its enemy's place and
    /// lent with its brief, of `briefs`, and `mine` where no enemy is, which is never read.
    fn catalogs_of<'a>(
        &self,
        data: &FightData<'a>,
        briefs: &'a CharacterBriefs,
        shown: &[ShownEnemy; ENEMIES_SEEN],
        mine: BriefedCatalog<'a>,
    ) -> [BriefedCatalog<'a>; ENEMIES_SEEN] {
        shown.map(|shown| {
            if !shown.identity.is_someone() {
                return mine;
            }
            let character = self.players[shown.body as usize].character;
            briefs.lend(character, &data.characters.get(character).moves)
        })
    }

    /// For whoever measures the planner, which no game does: what the computer player of the
    /// root player in `slot` would weigh and start on the next tick, shown the fight as it is
    /// now. `None` when that tick decides nothing: the computer doesn't play the slot, the
    /// tick is held back, the round isn't being fought, or the player is carrying something
    /// out. Nothing in the fight changes.
    fn decision_ahead(
        &self,
        data: &FightData,
        briefs: &CharacterBriefs,
        seat: &ComputerSeat,
    ) -> Option<WeighedDecision> {
        let slot = seat.slot as usize;
        let level = self.computer_level(slot)?;
        if !self.next_tick_reads_buttons() {
            return None;
        }
        // As the tick shows it the fight: at the level the slot is played at on this tick.
        let mut seat = *seat;
        seat.player.set_level(level, briefs);
        let me = &self.players[slot];
        let opponent_slot = me.faced_opponent(&self.players);
        let shown = self.shown_enemies(data, &seat, opponent_slot);
        let mut sight = self.sight_of(data, &seat, opponent_slot, &shown);
        let mine = briefs.lend(me.character, &data.characters.get(me.character).moves);
        self.own_markers(slot, mine.moves, &mut sight.me.markers_out);
        let theirs = self.catalogs_of(data, briefs, &shown, mine);
        seat.player
            .decision_ahead(&sight, mine, theirs, self.seat_acts(slot, self.is_fought()))
    }

    /// What the computer player of `seat` would make of the enemy it faces on the next tick:
    /// [`ComputerSeats::reading_ahead`].
    fn reading_ahead(&self, data: &FightData, briefs: &CharacterBriefs, seat: &ComputerSeat) -> Option<ReadingAhead> {
        let slot = seat.slot as usize;
        let level = self.computer_level(slot)?;
        if !self.next_tick_reads_buttons() {
            return None;
        }
        let mut seat = *seat;
        seat.player.set_level(level, briefs);
        let me = &self.players[slot];
        let opponent_slot = me.faced_opponent(&self.players);
        let shown = self.shown_enemies(data, &seat, opponent_slot);
        let mut sight = self.sight_of(data, &seat, opponent_slot, &shown);
        let mine = briefs.lend(me.character, &data.characters.get(me.character).moves);
        self.own_markers(slot, mine.moves, &mut sight.me.markers_out);
        let theirs = self.catalogs_of(data, briefs, &shown, mine);
        seat.player
            .reading_ahead(&sight, mine, theirs, self.seat_acts(slot, self.is_fought()))
    }

    /// The level the computer plays the root player in `slot` at, on this tick. `None` when a
    /// person plays it, or a script of training's.
    fn computer_level(&self, slot: usize) -> Option<i32> {
        if let Some(training) = self.training.filter(|training| training.dummy_slot == slot) {
            return match training.dummy.control {
                DummyControl::Computer => Some(training.dummy.ai_level),
                DummyControl::Manual | DummyControl::Cooperative => None,
            };
        }
        match self.players[slot].controller {
            Controller::Computer { level } => Some(level),
            Controller::Person { .. } => None,
        }
    }

    /// What the computer player of `seat` is shown on this tick, the fight having its player
    /// face the one in `opponent_slot`, and `shown` being the bodies it is shown for its
    /// enemies: all of it but its own markers out, which hold none, and which its caller puts
    /// in where it keeps the sight ([`own_markers`](Self::own_markers)). They are most of a
    /// sight, and made apart they were copied in.
    fn sight_of(
        &self,
        data: &FightData,
        seat: &ComputerSeat,
        opponent_slot: Option<usize>,
        shown: &[ShownEnemy; ENEMIES_SEEN],
    ) -> Sight {
        let slot = seat.slot as usize;
        let me = &self.players[slot];
        let character = data.characters.get(me.character);
        let scale = character.local_scale_in(data.game_width).factor();
        let size = body_size(me, scale);
        let speed =
            |key: ConstKey| truncate_f32_to_i16(character.constants.value(key) * scale * MOTION_FRACTION as f32);
        let (left_edge, right_edge) = screen_limits(data, &self.camera);
        // The screen's own edges, as what flies is held against them.
        let camera_x = self.camera.position().x;
        let half_width = self.camera.half_width(data.game_width);
        let life = me.life();
        // Who plays each side, its role tests and its count tests are read by its ways'
        // conditions alone: of a catalog whose ways ask nothing of the fight, none is looked at.
        let conditions_asked = !character.moves.way_conditions().is_empty();
        let enemies = shown.map(|shown| self.enemy_sight(data, seat, &shown, conditions_asked));
        let faced_root = opponent_slot.map(|faced| self.players.root_slot_of(faced));
        let faced = faced_root
            .map(|root| self.enemy_identity(data, root))
            .filter(|name| shown.iter().any(|shown| shown.identity == *name))
            .unwrap_or(EnemyIdentity::NOBODY);
        Sight {
            me: OwnSight {
                body: body_sight(me),
                previous_state: me.cells[cell::PREVIOUS_STATE_NUMBER],
                size,
                area: self.body_area(data, me, size),
                speeds: OwnSpeeds {
                    walk_forward: speed(WALK_FORWARD),
                    walk_back: speed(WALK_BACK),
                    jump_forward: speed(JUMP_FORWARD),
                },
                control: me.has_control(),
                can_recover: me.cells[cell::CAN_RECOVER] != 0,
                power: me.power(),
                power_maximum: me.power_maximum(),
                move_contact: me.cells[cell::MOVE_CONTACT] != 0,
                move_hit: me.cells[cell::MOVE_HIT],
                life_maximum: me.life_maximum(),
                mode: own_mode(me, &character.moves),
                // Its own press markers out and its hit pause, which its caller puts in
                // ([`own_markers`](Self::own_markers)).
                markers_out: MarkersOut::NONE,
                computer_level: if conditions_asked { computer_level_told(me) } else { 0 },
                role_tests_held: if conditions_asked {
                    own_role_tests_held(me, &character.moves)
                } else {
                    RoleTestsHeld::NONE
                },
                // Its own helpers and shots out, which the screen shows its player as it shows
                // anyone's.
                counts_held: if conditions_asked {
                    self.own_counts_held(slot, &character.moves)
                } else {
                    CountTestsHeld::NONE
                },
            },
            enemies,
            faced,
            hazards: self.hazards(data, other_side(me.side), me.position, shown),
            own_things: self.own_things(slot),
            own_attack: OwnAttack {
                serial: me.attack.started,
                landed: !me.attack.reached.is_empty(),
            },
            left_edge: truncate_f32_to_i32(left_edge),
            right_edge: truncate_f32_to_i32(right_edge),
            screen_left: truncate_f64_to_i32(camera_x - half_width),
            screen_right: truncate_f64_to_i32(camera_x + half_width),
            stage_left: truncate_f64_to_i32(data.stage_wall_left()),
            stage_right: truncate_f64_to_i32(data.stage_wall_right()),
            damage_taken: (seat.life - life).max(0),
            struck: was_struck(me, seat),
            partner_life: self.partner_life(slot),
            freeze: match seat.runs_in_pauses.held_by(self.pauses.kind_in_force()) {
                None => Freeze::None,
                Some(false) => Freeze::LetMove,
                Some(true) => Freeze::Held,
            },
            round_ticks_left: self.round.time_left,
            round_ticks_fought: self.round.fought_ticks,
        }
    }

    /// The life bar of the other root player of `slot`'s side, when it has one: what the
    /// screen shows of its partner, which is all a computer player is shown of it.
    fn partner_life(&self, slot: usize) -> Option<u16> {
        let side = self.players[slot].side;
        let partner = (0..self.players.root_count())
            .find(|other| *other != slot && self.players[*other].in_use && self.players[*other].side == side)?;
        Some(body_sight(&self.players[partner]).life)
    }

    /// Whether the computer player of the root player in `slot` acts on this tick: the round
    /// is being `fought`, its player is in the fight, and it isn't lying knocked out while
    /// its side fights on. A player knocked out beside a partner that still stands can do
    /// nothing for the rest of the round, so its computer decides nothing, holds nothing and
    /// leaves nothing to write down until the next one.
    ///
    /// The last of a side to fall, a player that fights alone among them, is left as it was:
    /// the round is called a few ticks later, and until then its computer goes on as on any
    /// tick. Stopping it there would change nothing it does, and would change the random
    /// numbers it has drawn by the next round, and so every fight of one against one.
    fn seat_acts(&self, slot: usize, fought: bool) -> bool {
        let me = &self.players[slot];
        let stands = |player: &Player| player.cells[cell::ALIVE] != 0;
        let its_side_fights_on = || {
            (0..self.players.root_count()).any(|other| {
                let partner = &self.players[other];
                other != slot && partner.in_use && partner.side == me.side && stands(partner)
            })
        };
        fought && me.in_use && (stands(me) || !its_side_fights_on())
    }

    /// What `seat`'s computer player is shown of the enemy `shown` is of, and who plays it
    /// where that is `level_asked`. `None` where no enemy is.
    fn enemy_sight(
        &self,
        data: &FightData,
        seat: &ComputerSeat,
        shown: &ShownEnemy,
        level_asked: bool,
    ) -> Option<EnemySight> {
        if !shown.identity.is_someone() {
            return None;
        }
        let body = &self.players[shown.body as usize];
        let scale = data
            .characters
            .get(body.character)
            .local_scale_in(data.game_width)
            .factor();
        // What a tick took off a body is told from the body's life on the tick before: of
        // the same body, shown for the same enemy.
        let before = seat
            .shown
            .iter()
            .find(|before| before.identity == shown.identity && before.body == shown.body);
        let lost = before.map_or(0, |before| before.life - shown.life);
        let dealt = lost > 0 && self.was_hit_by(body, seat.slot as usize);
        // What its picture shows on this tick, looked up once for where it can be hit and
        // where it hits.
        let shown_element = shown_element_of(data, body);
        Some(EnemySight {
            identity: shown.identity,
            shown: EnemyBody {
                body: body_sight(body),
                area: hurt_area_in(shown_element, body),
                attack_area: attack_area_in(shown_element, body),
                power: self.power_shown(data, body.side),
                action: body.animation_number(),
                stands_in: body.helper.is_some(),
                enemys_own_state: self.players[shown.root as usize].state_number(),
            },
            size: body_size(body, scale),
            life_maximum: body.life_maximum(),
            power_maximum: self.power_maximum(body.side),
            damage_dealt: if dealt { lost } else { 0 },
            computer_level: if level_asked {
                computer_level_told(&self.players[shown.root as usize])
            } else {
                0
            },
        })
    }

    /// The name a computer player is given for the enemy in `slot`, a root player or a helper
    /// of one: its root player's slot, and how many members of its team came into that slot
    /// before the one that fights now. A helper is its root player's body to whoever fights
    /// it, and has its name; the next member of a team that fights in turns is another enemy,
    /// though it stands in the same slot.
    ///
    /// It is read off the fight as it stands, and nothing is kept for it: a fight gone back
    /// to an earlier tick names its enemies as it did then.
    fn enemy_identity(&self, data: &FightData, slot: usize) -> EnemyIdentity {
        let root = self.players.root_slot_of(slot);
        let members_before = self.members_before(data, self.players[root].side);
        // Cut to what a name holds: two members of an endless team that many apart are never
        // both remembered.
        EnemyIdentity::new(root as u8, members_before as u16)
    }

    /// What the root player in `slot` fired or placed that is still there, named as hazards
    /// are, the newest first: its projectiles, its helpers' among them, and its helpers.
    fn own_things(&self, slot: usize) -> [OwnThing; OWN_THINGS_SEEN] {
        let mut things = [OwnThing::default(); OWN_THINGS_SEEN];
        let mut born = [0u32; OWN_THINGS_SEEN];
        let mut count = 0;
        let mut take = |thing: OwnThing, when: u32| {
            let place = born[..count].iter().position(|kept| when > *kept).unwrap_or(count);
            if place >= OWN_THINGS_SEEN {
                return;
            }
            count = (count + 1).min(OWN_THINGS_SEEN);
            for moved in (place + 1..count).rev() {
                things[moved] = things[moved - 1];
                born[moved] = born[moved - 1];
            }
            things[place] = thing;
            born[place] = when;
        };
        for owned in self
            .players
            .in_use()
            .filter(|owned| self.players.root_slot_of(*owned) == slot)
        {
            let player = &self.players[owned];
            for projectile in &player.projectiles {
                let ended = matches!(projectile.phase, ProjectilePhase::Hit | ProjectilePhase::Cancelled);
                let thing = OwnThing {
                    identity: hazard_name(
                        NamedHazard::Projectile,
                        projectile_room(slot, projectile.place),
                        projectile.born,
                    ),
                    hits: projectile.can_hit() || projectile.hit_pause > 0 && !ended,
                    touched: projectile.touched,
                    ended,
                };
                take(thing, projectile.born);
            }
            if let Some(helper) = &player.helper {
                let thing = OwnThing {
                    identity: hazard_name(NamedHazard::Helper, owned, helper.born),
                    hits: player.move_type() == MoveType::Attack,
                    touched: player.cells[cell::MOVE_CONTACT] != 0,
                    ended: false,
                };
                take(thing, helper.born);
            }
        }
        things
    }

    /// How many members of `side`'s team fought before the ones that fight now.
    fn members_before(&self, data: &FightData, side: usize) -> u32 {
        match &self.score.endless {
            // An endless team's members take its seats in turn, so how far it has got through
            // them says nothing: its count of members does.
            Some(endless) if data.teams.is_endless(side) => endless.fighting_number,
            _ => self.score.teams[side].knocked_out().len() as u32,
        }
    }

    /// The sight the computer player of `seat` would be shown of the fight as it is now.
    fn seat_sees(&self, data: &FightData, seat: &ComputerSeat) -> Sight {
        let me = &self.players[seat.slot as usize];
        let opponent_slot = me.faced_opponent(&self.players);
        let shown = self.shown_enemies(data, seat, opponent_slot);
        let mut sight = self.sight_of(data, seat, opponent_slot, &shown);
        let mine = &data.characters.get(me.character).moves;
        self.own_markers(seat.slot as usize, mine, &mut sight.me.markers_out);
        sight
    }

    /// Whether what last hit `hit` was the root player in `root_slot`, or something of its.
    /// Something that is gone by now is taken to have been when that root player is the only
    /// one of its side in the fight, since nobody else can have sent it. With a partner in
    /// the fight nothing says which of the two it was of, and it is taken to be nobody's:
    /// what the partner took off someone is never said to be this player's doing.
    fn was_hit_by(&self, hit: &Player, root_slot: usize) -> bool {
        let attacker = self
            .players
            .in_use()
            .find(|slot| self.players[*slot].id() == hit.get_hit.attacker_id);
        match attacker {
            Some(attacker) => self.players.root_slot_of(attacker) == root_slot,
            None => !self.has_a_partner(root_slot),
        }
    }

    /// Whether another root player of `slot`'s side is in the fight.
    fn has_a_partner(&self, slot: usize) -> bool {
        let side = self.players[slot].side;
        (0..self.players.root_count())
            .any(|other| other != slot && self.players[other].in_use && self.players[other].side == side)
    }

    /// What of `side` can hit, besides the bodies `shown` for its enemies: its projectiles as
    /// the screen draws them, its helpers that are attacking, and a root player that is while a
    /// helper of its is shown in its place. The nearest `position` first, and of two as near,
    /// the one in the lower slot; the rest are left out.
    ///
    /// A helper is among those only while the states it runs can make a hit, or go on into a
    /// state that can, as its character's files tell anyone who reads them: one sent out only
    /// to push, whose code holds no attack and leads to none, isn't, though its picture has an
    /// attack box. One winding up for a hit is: what is on its way to a hit is shown as an
    /// attack being made, as a body's wind-up is, and the screen shows it coming before it
    /// hits. So is one whose state makes a helper that can hit, as something sent out that
    /// may: its own boxes are shown hitting nothing, as they do.
    ///
    /// A projectile ending at a bound or at its time can still hit, and is among those. One
    /// that the screen shows bursting on what it hit, or put out by another projectile, is
    /// shown as that, not hitting, once it displays an action other than the one it flew with:
    /// until then, and all along for an ending that plays the action it flew with, it looks as
    /// it did in flight and is shown so. Such an ending threatens nothing: it is given only a
    /// place no threat took, the nearest first, and never keeps one from being shown. An
    /// ending whose picture draws nothing isn't shown.
    ///
    /// The boxes are read from the players and their characters' tables, as a hit check reads
    /// them, and never from what the last check found: a restored fight shows the same.
    fn hazards(
        &self,
        data: &FightData,
        side: usize,
        position: GameVector,
        shown: &[ShownEnemy; ENEMIES_SEEN],
    ) -> [Option<Hazard>; HAZARDS_SEEN] {
        // Each list is made when something is first put in it: on most ticks nothing is.
        let mut threats = None;
        let mut endings = None;
        for slot in self.players.in_use().filter(|slot| self.players[*slot].side == side) {
            let player = &self.players[slot];
            // Whose it is shows on the screen: a shot leaves someone, and a helper is someone's.
            let root = self.players.root_slot_of(slot);
            let maker = self.enemy_identity(data, root);
            for projectile in &player.projectiles {
                let shown = data.characters.get(projectile.animation_owner);
                let animation = shown.animations.at(projectile.animation_index);
                let ending = projectile.shows_its_ending();
                if ending && projectile.animation.frame(animation).sprite.group < 0 {
                    // A negative group, which no sprite file holds: it draws nothing.
                    continue;
                }
                let harmless = ending && matches!(projectile.phase, ProjectilePhase::Hit | ProjectilePhase::Cancelled);
                let boxes = &shown.collision;
                let element = boxes.element(projectile.boxes_from + projectile.animation.element() as u32);
                let left = projectile.facing.is_left();
                let list = if harmless { &mut endings } else { &mut threats };
                NearestHazards::made(list, position).take(Hazard {
                    action: animation.number,
                    maker,
                    identity: hazard_name(
                        NamedHazard::Projectile,
                        projectile_room(root, projectile.place),
                        projectile.born,
                    ),
                    area: if element.has_attack() {
                        placed(projectile.position, element.attack_bounds, left)
                    } else {
                        placed(projectile.position, a_point(), left)
                    },
                    motion: motion(projectile.velocity),
                    source: HazardSource::Projectile,
                    // What flies is what hits, on the ticks it shows no box as on the others,
                    // until it is seen to have burst or been put out.
                    hits: !harmless,
                });
            }
            // A body shown among the enemies is seen there, and counts once.
            let is_shown = shown
                .iter()
                .any(|shown| shown.identity.is_someone() && shown.body as usize == slot);
            if is_shown || player.move_type() != MoveType::Attack {
                continue;
            }
            // A helper whose states lead to no hit, and send out nothing that does, pushes at
            // most, whatever boxes its picture has: it is no hazard, as its character's files
            // say. One that only sends out what may hit is a hazard, and its own boxes hit
            // nothing.
            let (leads, sends) = match player.helper {
                Some(_) => (
                    player.runs_a_state_that_leads_to_a_hit(&data.characters),
                    player.runs_a_state_that_sends_what_leads_to_a_hit(&data.characters),
                ),
                None => (true, false),
            };
            if !leads && !sends {
                continue;
            }
            let boxes = &data.characters.get(player.animation_owner).collision;
            let element = boxes.element(player.boxes_from + player.animation.element() as u32);
            let origin = player.position + player.draw_offset;
            let left = player.facing.is_left();
            let bounds = if element.has_attack() {
                element.attack_bounds
            } else if element.has_hurt() {
                element.hurt_bounds
            } else {
                a_point()
            };
            NearestHazards::made(&mut threats, position).take(Hazard {
                action: player.animation_number(),
                maker,
                identity: match &player.helper {
                    Some(helper) => hazard_name(NamedHazard::Helper, slot, helper.born),
                    None => hazard_name(NamedHazard::Root, slot, self.members_before(data, side)),
                },
                area: placed(origin, bounds, left),
                motion: motion(player.velocity),
                source: if player.helper.is_some() {
                    HazardSource::Helper
                } else {
                    HazardSource::Player
                },
                hits: leads && element.has_attack(),
            });
        }
        NearestHazards::put_together(position, threats, endings)
    }

    /// Around what of `player`'s body can be hit on this tick, as the screen shows it. Nothing
    /// wide, on a tick it shows nothing that can be.
    fn hurt_area(&self, data: &FightData, player: &Player) -> Area {
        hurt_area_in(shown_element_of(data, player), player)
    }

    /// The power `side`'s bar shows, in power points: the least that draws what its bar and
    /// its counter of levels show ([`least_power_shown`]). That
    /// is as fine as the bar is drawn, in whole pixels of the range the fight screen's files
    /// give it, and no finer: the power itself is one of the player's numbers, which the
    /// screen doesn't show. A side shares one bar, which follows its leader's power.
    fn power_shown(&self, data: &FightData, side: usize) -> u16 {
        let leader = &self.players[self.players.leader_of(side)];
        let range = data.fight_screen.power_bars[side].bar.range;
        let shown_power = self.fight_screen.power_bars[side].shown_power;
        let shown = least_power_shown(range, shown_power, leader.power_maximum());
        shown.clamp(0, MOST_POWER_SEEN) as u16
    }

    /// All the power `side`'s bar can hold: its leader's, whose power the bar follows.
    fn power_maximum(&self, side: usize) -> i32 {
        let leader = &self.players[self.players.leader_of(side)];
        leader.power_maximum().clamp(0, MOST_POWER_SEEN)
    }

    /// Around what of `player`'s body can be hit on this tick. Around its size, as its
    /// constants give it, on a tick it shows nothing that can be.
    fn body_area(&self, data: &FightData, player: &Player, size: BodySize) -> Area {
        let shown = self.hurt_area(data, player);
        if shown.is_shown() {
            return shown;
        }
        let around = |value: f64| truncate_f64_to_i16(value.clamp(i16::MIN as f64, i16::MAX as f64));
        Area {
            left: around(player.position.x - size.front as f64),
            top: around(player.position.y - size.height as f64),
            right: around(player.position.x + size.front as f64),
            bottom: around(player.position.y),
        }
    }
}

/// The boxes of what `player`'s picture shows on this tick, as its character's table has them.
fn shown_element_of<'a>(data: &'a FightData, player: &Player) -> &'a ElementBoxes {
    let boxes = &data.characters.get(player.animation_owner).collision;
    boxes.element(player.boxes_from + player.animation.element() as u32)
}

/// Around what of `player`'s body can be hit on this tick, its picture showing `element`
/// ([`SeenFight::hurt_area`]).
fn hurt_area_in(element: &ElementBoxes, player: &Player) -> Area {
    if element.has_hurt() {
        let origin = player.position + player.draw_offset;
        return placed(origin, element.hurt_bounds, player.facing.is_left());
    }
    Area::default()
}

/// Around what `player`'s body hits with on this tick, its picture showing `element`, as the
/// screen draws it: the boxes of its picture, whether or not a hit is under way. Nothing wide,
/// on a tick its picture has none.
fn attack_area_in(element: &ElementBoxes, player: &Player) -> Area {
    if element.has_attack() {
        let origin = player.position + player.draw_offset;
        return placed(origin, element.attack_bounds, player.facing.is_left());
    }
    Area::default()
}

/// A number that changes whenever a player's attack reaches `player`, hit, guarded or taken
/// over by its `HitOverride`: how many times one has, as the fight counts them.
fn attacks_reached(player: &Player) -> u32 {
    player.get_hit.times_reached
}

/// Whether a hit reached `player` since `seat` was last shown it, taken or guarded. An
/// attack of a player's that reached it is told by [`attacks_reached`], a throw among them.
/// What flies isn't: its hit starts the shake of whoever it hits anew, or leaves life to come
/// off once that player's next states have run. Something that flies, takes nothing and
/// shakes for no longer than what was left of the last hit's shake goes untold.
fn was_struck(player: &Player, seat: &ComputerSeat) -> bool {
    attacks_reached(player) != seat.reached || player.get_hit.shake_time > seat.shake || player.get_hit.damage > 0
}

/// Which of the modes `moves`, its character's catalog, has measured `player` is in: told
/// from its own state and its own variables, as a person knows what their own character is
/// in. `None` for the plain condition, and while it is in another character's states.
fn own_mode(player: &Player, moves: &MoveCatalog) -> Option<u8> {
    if moves.modes().is_empty() || player.state_owner != player.character {
        return None;
    }
    let variables = &player.cells[cell::FIRST_VARIABLE..cell::FIRST_VARIABLE + cell::VARIABLE_COUNT];
    moves.mode_shown(player.state_number(), variables, &player.float_variables)
}

/// Who plays `player`, as the fight answers `AILevel` of it where it says who plays: the level the
/// computer plays it at, 0 for a person.
fn computer_level_told(player: &Player) -> u8 {
    player.cells[cell::COMPUTER_LEVEL].clamp(0, u8::MAX as i32) as u8
}

/// Which of the role tests of `moves`, its character's catalog, hold of `player`'s own
/// variables, by their places in the catalog's list. Its own variables, which only its own
/// character's files write.
fn own_role_tests_held(player: &Player, moves: &MoveCatalog) -> RoleTestsHeld {
    let mut held = RoleTestsHeld::NONE;
    for (place, test) in moves.role_tests().iter().enumerate() {
        if own_variable(player, test.variable).is_some_and(|value| test.holds(value)) {
            held = held.with(place);
        }
    }
    held
}

/// What `player`'s own `variable` holds, as the fight compares it with a number: `None` for an
/// index past those it has.
fn own_variable(player: &Player, variable: OwnVariable) -> Option<f32> {
    let index = usize::try_from(variable.index).ok()?;
    match variable.kind {
        VariableKind::Int => (index < cell::VARIABLE_COUNT).then(|| player.cells[cell::FIRST_VARIABLE + index] as f32),
        VariableKind::SystemInt => {
            (index < cell::SYSTEM_VARIABLE_COUNT).then(|| player.cells[cell::FIRST_SYSTEM_VARIABLE + index] as f32)
        }
        VariableKind::Float => player.float_variables.get(index).copied(),
        VariableKind::SystemFloat => player.system_float_variables.get(index).copied(),
    }
}

/// The box of something that shows none: where it is, and no more.
/// The nearest of some hazards to a player's axis, as they are taken in: of two as near, the
/// one taken first.
struct NearestHazards {
    hazards: [Option<Hazard>; HAZARDS_SEEN],
    aways: [f64; HAZARDS_SEEN],
    position: GameVector,
}

impl NearestHazards {
    fn new(position: GameVector) -> Self {
        Self {
            hazards: [None; HAZARDS_SEEN],
            aways: [f64::MAX; HAZARDS_SEEN],
            position,
        }
    }

    fn take(&mut self, hazard: Hazard) {
        let middle = (hazard.area.left as f64 + hazard.area.right as f64) / 2.0;
        let away = (middle - self.position.x).abs();
        let Some(place) = self.aways.iter().position(|kept| away < *kept) else {
            return;
        };
        self.aways.copy_within(place..HAZARDS_SEEN - 1, place + 1);
        self.hazards.copy_within(place..HAZARDS_SEEN - 1, place + 1);
        self.aways[place] = away;
        self.hazards[place] = Some(hazard);
    }

    /// The list `list` holds, made for a player at `position` if it wasn't yet.
    fn made(list: &mut Option<Self>, position: GameVector) -> &mut Self {
        list.get_or_insert_with(|| Self::new(position))
    }

    /// The `threats` and after them as many of the `endings` as there is room left, each list
    /// made when something was first put in it: a list never made holds nothing.
    fn put_together(
        position: GameVector,
        threats: Option<Self>,
        endings: Option<Self>,
    ) -> [Option<Hazard>; HAZARDS_SEEN] {
        match (threats, endings) {
            (None, None) => [None; HAZARDS_SEEN],
            (threats, endings) => threats
                .unwrap_or_else(|| Self::new(position))
                .then_in_the_room_left(&endings.unwrap_or_else(|| Self::new(position))),
        }
    }

    /// These, and after them as many of `others`, the nearest first, as there is room left.
    fn then_in_the_room_left(mut self, others: &Self) -> [Option<Hazard>; HAZARDS_SEEN] {
        let taken = self.hazards.iter().flatten().count();
        for (place, other) in self.hazards[taken..].iter_mut().zip(others.hazards.iter().flatten()) {
            *place = Some(*other);
        }
        self.hazards
    }
}

fn a_point() -> CollisionBox {
    CollisionBox::between(IVec2::ZERO, IVec2::ZERO)
}

/// `bounds`, which count from `origin` and face right, where they are on the stage for
/// something that faces left or right.
fn placed(origin: GameVector, bounds: CollisionBox, facing_left: bool) -> Area {
    let (near, far) = if facing_left {
        (-bounds.bottom_right.x, -bounds.top_left.x)
    } else {
        (bounds.top_left.x, bounds.bottom_right.x)
    };
    let at =
        |from: f64, offset: i32| truncate_f64_to_i16((from + offset as f64).clamp(i16::MIN as f64, i16::MAX as f64));
    Area {
        left: at(origin.x, near),
        top: at(origin.y, bounds.top_left.y),
        right: at(origin.x, far),
        bottom: at(origin.y, bounds.bottom_right.y),
    }
}

fn spot(position: GameVector) -> Spot {
    Spot {
        x: truncate_f64_to_i32(position.x),
        y: truncate_f64_to_i32(position.y),
    }
}

fn motion(velocity: GameVector) -> Motion {
    let sixteenths =
        |speed: f64| truncate_f64_to_i16((speed * MOTION_FRACTION as f64).clamp(i16::MIN as f64, i16::MAX as f64));
    Motion {
        x: sixteenths(velocity.x),
        y: sixteenths(velocity.y),
    }
}

/// What the screen shows of `player`.
pub(crate) fn body_sight(player: &Player) -> BodySight {
    BodySight {
        spot: spot(player.position),
        motion: motion(player.velocity),
        facing_left: player.facing.is_left(),
        state_type: player.state_type(),
        move_type: player.move_type(),
        state: player.state_number(),
        state_time: player.time().clamp(0, u16::MAX as i32) as u16,
        in_own_states: player.state_owner == player.character,
        life: thousandths_of(player.life().max(0), player.life_maximum()).min(WHOLE_LIFE) as u16,
    }
}

/// How big `player`'s body is in game units, `scale` being its character's.
pub(crate) fn body_size(player: &Player, scale: f32) -> BodySize {
    let size = &player.size;
    BodySize {
        front: truncate_f32_to_i16(size.ground_front as f32 * size.scale.x * scale),
        height: truncate_f32_to_i16(size.height as f32 * size.scale.y * scale),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A hazard `x` units along, hitting or ending harmlessly, named `name`.
    fn hazard_at(x: i16, hits: bool, name: u32) -> Hazard {
        Hazard {
            area: Area {
                left: x,
                top: -10,
                right: x,
                bottom: 0,
            },
            motion: Motion::default(),
            source: HazardSource::Projectile,
            hits,
            action: 0,
            maker: EnemyIdentity::NOBODY,
            identity: HazardIdentity::new(name),
        }
    }

    #[test]
    fn a_harmless_ending_takes_only_a_place_no_threat_took() {
        let at = GameVector::new(0.0, 0.0);
        let names = |hazards: &[Option<Hazard>; HAZARDS_SEEN]| -> Vec<u32> {
            hazards
                .iter()
                .flatten()
                .map(|hazard| hazards_name(hazard.identity))
                .collect()
        };
        // As many threats as are shown, all farther than an ending right there.
        let mut threats = NearestHazards::new(at);
        let mut endings = NearestHazards::new(at);
        for place in 0..HAZARDS_SEEN as u32 {
            threats.take(hazard_at(100 + place as i16, true, 10 + place));
        }
        endings.take(hazard_at(1, false, 99));
        let full = threats.then_in_the_room_left(&endings);
        assert_eq!(names(&full), (10..10 + HAZARDS_SEEN as u32).collect::<Vec<_>>());
        // With room, the nearest endings after every threat.
        let mut threats = NearestHazards::new(at);
        let mut endings = NearestHazards::new(at);
        threats.take(hazard_at(100, true, 1));
        threats.take(hazard_at(50, true, 2));
        endings.take(hazard_at(30, false, 3));
        endings.take(hazard_at(1, false, 4));
        let with_room = threats.then_in_the_room_left(&endings);
        assert_eq!(names(&with_room), [2, 1, 4, 3]);
    }

    /// Lists made only when something is first put in them put together as two lists made
    /// beforehand do, as main makes them, whichever of them anything is put in.
    #[test]
    fn hazard_lists_made_when_first_put_in_put_together_as_lists_made_beforehand() {
        let at = GameVector::new(3.0, 0.0);
        let mut compared = 0;
        for taken in 0..1_u32 << 9 {
            // Up to nine hazards, each a threat or an ending as the bits say.
            let count = taken.count_ones() as usize;
            let (mut threats, mut endings) = (None, None);
            let (mut every_threat, mut every_ending) = (NearestHazards::new(at), NearestHazards::new(at));
            for place in 0..count as u32 {
                let x = ((taken.wrapping_mul(37) + place * 53) % 400) as i16 - 200;
                let hits = taken >> place & 1 == 1;
                let hazard = hazard_at(x, hits, place + 1);
                let (made_when_put_in, made_beforehand) = if hits {
                    (&mut threats, &mut every_threat)
                } else {
                    (&mut endings, &mut every_ending)
                };
                NearestHazards::made(made_when_put_in, at).take(hazard);
                made_beforehand.take(hazard);
            }
            assert_eq!(
                NearestHazards::put_together(at, threats, endings),
                every_threat.then_in_the_room_left(&every_ending),
                "{taken:b}"
            );
            compared += 1;
        }
        assert_eq!(compared, 512);
    }

    /// The number a name was made of, for the test that made it.
    fn hazards_name(identity: HazardIdentity) -> u32 {
        let mut number = 0;
        identity.fold(|value| number = value);
        number
    }

    /// How much of the budget a seat leaves free: about a kibibyte for what each enemy is
    /// expected to follow a move with, what is left of 768 bytes for groups of what an
    /// opponent uses worked out ahead of decisions, and the rest spare. Of the 2,304 bytes once
    /// kept free, 64 were given to coming in on an enemy that keeps firing, and are taken: the
    /// plan itself (`ApproachPlan`) and the last strike on its player read with what dealt it.
    /// 32 more were given to what each enemy was seen to begin over all situations together,
    /// which every situation's shares borrow from (`OpponentHabits`), and 616 of the 768 to
    /// which moves the enemy faced is expected to begin each kind with (`ExpectedMoves`).
    /// 144 more were given to learning from its own results: how often each of its moves
    /// touched each enemy where it was begun (`ContactRecord`, 320 bytes an enemy), the
    /// attacks it follows until they touch or miss (`OwnAttempts`, 104), and what each plan
    /// guessed of its move's touching (`ContactGuess`, in every plan kept), less what its
    /// moves' own experience no longer keeps (640 of 1,408): the fading and scoring of what
    /// they came to. 64 more were given to the levels of the power bar at which a move whose
    /// power need or cost couldn't be read is tried again (a byte for each move kept, in
    /// `MoveExperiences`). 16 more to the pools each enemy's contact record weighs a move not
    /// yet tried with (eight bytes a record). 72 more to bounding caution chosen with nothing
    /// needed now: the allowance's spans and fought ticks and what the plan under way is
    /// charged to (`CautionAllowance`, `CautionCharge`), and the counters that measure it.
    /// 72 more to the directions its hands held lately, which a press is read after for the
    /// rest rule (`HeldDirections`). 8 more to what its player fired on the last tick that no
    /// attempt took, as it was shown, and the state it was in, for an attack that fires on the
    /// tick it is entered (`OwnAttempts`, 116 now, in room the seat had). 64 more are set aside
    /// for the buttons its hands held lately, press and release, which a press is read after
    /// for the rest rule as the directions are: three presses of one button meant for three
    /// moves can finish the command of a fourth. 24 more go to how often this opponent has hit
    /// its landings: 8 an enemy record for the rates by kind of take-off and what was seen of
    /// him (`LandingRates`), and the landing it is waiting to see the end of (`PendingLanding`).
    /// 2,424 came back when the briefs of its own character and of each enemy's left the seat to
    /// be lent on each tick (`CharacterBriefs`): three of 816 bytes, less the 8 of the digest each
    /// left in its place. 8 go to the tick of the oldest hit no choice has answered yet
    /// (`OwnEvents`), with alignment. 64 go to what each of its character's ways comes to in
    /// the fight, two bits a condition, and the facts and digest they were worked out with
    /// (`WayVerdicts`). 32 go to the finishing window it sees and the finisher it awaits there,
    /// and the five counters of what became of them (`FinishingEpisode`), for whoever counts.
    /// 256 go to the state each enemy's own body is in beside a helper of its that stands in
    /// for it, four bytes a tick kept (`EnemyBody::enemys_own_state`): what a way asks of
    /// `enemy, StateNo`. 16 go to the state of the body seen in each enemy's place, which
    /// `p2stateno` asks, among the facts the verdicts were worked out with (`EnemyFacts`).
    /// 272 go to how long each enemy stays held, 136 an enemy record: what was watched of it
    /// in sixteen states of being hit or down and the six last states of the spell it is in
    /// (`HeldTimes`), and the computer's own last hit on it (`HitLanded`). 8 go to the name of
    /// what was read coming when the choice kept for getting up was weighed, with alignment.
    /// 648 go to the moves the other enemy was expected to begin each kind with, kept aside
    /// while the one faced is (`ExpectedMoves`), with alignment: put back when it is faced
    /// again, where they were worked out anew on every turn between two enemies.
    const LEFT_FREE: usize =
        2304 - 64 - 32 - 616 - 144 - 64 - 16 - 72 - 72 - 8 - 64 - 24 + 2424 - 8 - 64 - 32 - 256 - 272 - 16 - 8 - 648;

    #[test]
    fn a_seat_and_all_its_player_keeps_fit_the_budget_of_one_root_player() {
        let size = std::mem::size_of::<ComputerSeat>();
        let budget = crate::STATE_BUDGET_BYTES;
        eprintln!(
            "a seat with its computer player: {size} bytes of {budget}, {} left",
            budget - size
        );
        eprintln!(
            "of which learning from its own results: {} bytes a contact record, {} the attempts \
             followed, {} a guess, {} its moves' own experience",
            std::mem::size_of::<crate::ContactRecord>(),
            std::mem::size_of::<crate::OwnAttempts>(),
            std::mem::size_of::<crate::ContactGuess>(),
            std::mem::size_of::<crate::MoveExperiences>(),
        );
        assert!(size <= budget, "{size} bytes of {budget}");
        assert!(
            budget - size >= LEFT_FREE,
            "{} bytes left, of {LEFT_FREE} kept free",
            budget - size
        );
    }

    #[test]
    fn what_a_seat_keeps_to_tell_its_player_of_a_tick_is_folded() {
        let folded = |seat: &ComputerSeat| {
            let mut sum = Vec::new();
            seat.fold(|value| sum.push(value));
            sum
        };
        let seat = ComputerSeat::new(0, LOWEST_AI_LEVEL, Policy::Adaptive, 1);
        assert_eq!(folded(&seat), folded(&seat.clone()));
        let shown = ShownEnemy {
            identity: EnemyIdentity::new(1, 0),
            root: 1,
            body: 1,
            life: 1000,
            ..ShownEnemy::default()
        };
        // Each of these decides something it is shown: what a tick took, whether a hit
        // reached it, what a tick took off an enemy, and whether a pause held its player.
        let others = [
            ComputerSeat { life: 5, ..seat },
            ComputerSeat { shake: 3, ..seat },
            ComputerSeat { reached: 7, ..seat },
            ComputerSeat {
                opponent: Some(1),
                ..seat
            },
            ComputerSeat {
                shown: [shown, ShownEnemy::default()],
                ..seat
            },
            ComputerSeat {
                shown: [ShownEnemy { life: 999, ..shown }, ShownEnemy::default()],
                ..seat
            },
            ComputerSeat {
                runs_in_pauses: PausesRunIn {
                    pause: true,
                    super_pause: false,
                },
                ..seat
            },
        ];
        for (place, other) in others.iter().enumerate() {
            assert_ne!(folded(other), folded(&seat), "seat {place}");
        }
        assert_ne!(folded(&others[4]), folded(&others[5]));
    }
}
