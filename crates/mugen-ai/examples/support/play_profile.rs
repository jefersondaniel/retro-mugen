//! [`PlayProfile`]: how one side of a match played, in the terms someone watching would use:
//! how often it attacked, how much of that was special moves and how much was done in the
//! air, how often it jumped, how many of the attacks that reached it it guarded, what a hit
//! cost it, and how much of the fight it spent attacking and how much being hit. And what
//! became of it when it was knocked off its feet: how often it fell, how often a fall reached
//! the floor, how often it recovered in the air or as it landed, and how long it lay there.
//!
//! It is read from the screen for either side, whoever plays it, so that a computer player
//! at a level can be set beside a person: the same numbers come out of a play log. A level
//! that attacks as often as a person and lands as often, and takes twice as much with each
//! hit because half its attacks are special moves, is no match for that person, and no count
//! of wins against scripts says so.

use mugen_characters::{MoveCatalog, MoveRole};
use mugen_expressions::{cell, MoveType, StateType};
use mugen_fight::Player;

/// The states of standing and of walking.
const STAND_STATE: i32 = 0;
const WALK_STATE: i32 = 20;
/// The state a jump starts in.
const JUMP_START_STATE: i32 = 40;
/// The states of a guarded hit, standing, crouching and in the air.
const GUARDED_HIT_STATES: std::ops::RangeInclusive<i32> = 150..=155;
/// The common states of a fall, as the 1.1 documentation describes them and every character
/// has them from the common state file: falling after a hit, and being tripped.
const FALLING_STATE: i32 = 5050;
const TRIP_HIT_STATE: i32 = 5070;
/// The common states of the floor: hitting the ground from a fall, and lying down.
const HIT_GROUND_STATE: i32 = 5100;
const LYING_DOWN_STATE: i32 = 5110;
/// The common states of a recovery from a fall: near the ground, landing on its feet, and in
/// the air.
const GROUND_RECOVERY_STATE: i32 = 5200;
const AIR_RECOVERY_STATE: i32 = 5210;
/// What life is counted in: thousandths of a bar.
const WHOLE_LIFE: i64 = 1000;

/// How one side played, in one match or in many added up.
#[derive(Clone, Copy, Default)]
pub struct PlayProfile {
    pub fought_ticks: u32,
    /// The attacks it started, and those of them that were special moves, things fired or
    /// hypers, and those made in the air.
    pub attacks: u32,
    pub special_attacks: u32,
    pub air_attacks: u32,
    pub jumps: u32,
    /// The times an attack reached it: those it took, each string of hits once, and those it
    /// guarded.
    pub times_hit: u32,
    pub times_guarded: u32,
    /// The life it lost, in thousandths of its bar.
    pub life_lost: u32,
    /// The fought ticks it spent in an attack, and those it spent hit: someone hit for near
    /// half a match didn't get to play it.
    pub attacking_ticks: u32,
    pub hit_ticks: u32,
    /// The fought ticks it stood where it was, free to do anything, those it walked, and
    /// those it was off the ground without attacking or being hit.
    pub standing_ticks: u32,
    pub walking_ticks: u32,
    pub jumping_ticks: u32,
    /// The times it was knocked off its feet, and those of them that reached the floor. One
    /// hit again on the way down is still one fall. A fall is seen when its player goes into
    /// a common falling state or lies down, so one made of a character's own states that
    /// never reaches the floor isn't counted.
    pub falls: u32,
    pub falls_to_the_floor: u32,
    /// The falls it recovered from, in the air and as it came to the ground: never more than
    /// one for a fall.
    pub air_recoveries: u32,
    pub ground_recoveries: u32,
    /// The fought ticks it was lying down, getting up among them; those its move type was
    /// being hit, a guarded hit among them, which is more than `hit_ticks`; and those it had
    /// no control, whatever it was doing.
    pub lying_ticks: u32,
    pub get_hit_ticks: u32,
    pub no_control_ticks: u32,
}

/// How many numbers a profile is: its columns.
pub const PROFILE_COLUMNS: usize = 20;

impl PlayProfile {
    pub fn add(&mut self, other: &PlayProfile) {
        self.fought_ticks += other.fought_ticks;
        self.attacks += other.attacks;
        self.special_attacks += other.special_attacks;
        self.air_attacks += other.air_attacks;
        self.jumps += other.jumps;
        self.times_hit += other.times_hit;
        self.times_guarded += other.times_guarded;
        self.life_lost += other.life_lost;
        self.attacking_ticks += other.attacking_ticks;
        self.hit_ticks += other.hit_ticks;
        self.standing_ticks += other.standing_ticks;
        self.walking_ticks += other.walking_ticks;
        self.jumping_ticks += other.jumping_ticks;
        self.falls += other.falls;
        self.falls_to_the_floor += other.falls_to_the_floor;
        self.air_recoveries += other.air_recoveries;
        self.ground_recoveries += other.ground_recoveries;
        self.lying_ticks += other.lying_ticks;
        self.get_hit_ticks += other.get_hit_ticks;
        self.no_control_ticks += other.no_control_ticks;
    }

    /// What became of it off its feet, as a line reads it: falls a minute of fighting, those
    /// in a hundred that reached the floor and that it recovered from in the air and at the
    /// ground, and the ticks in a hundred it lay down, was in get-hit states and had no
    /// control.
    pub fn falls_line(&self) -> String {
        const TICKS_A_MINUTE: u64 = 3600;
        let in_a_hundred = |part: u32, whole: u32| part as u64 * 100 / whole.max(1) as u64;
        format!(
            "falls {:>4} ({:>2} a minute), to the floor {:>2}%, recovered in the air {:>2}% at the ground {:>2}%, lying down {:>2}% of the time, in get-hit states {:>2}%, without control {:>2}%",
            self.falls,
            self.falls as u64 * TICKS_A_MINUTE / self.fought_ticks.max(1) as u64,
            in_a_hundred(self.falls_to_the_floor, self.falls),
            in_a_hundred(self.air_recoveries, self.falls),
            in_a_hundred(self.ground_recoveries, self.falls),
            in_a_hundred(self.lying_ticks, self.fought_ticks),
            in_a_hundred(self.get_hit_ticks, self.fought_ticks),
            in_a_hundred(self.no_control_ticks, self.fought_ticks),
        )
    }

    /// The numbers as a line reads them: attacks and jumps a minute of fighting, special
    /// moves and attacks in the air in a hundred attacks, guarded in a hundred of what reached
    /// it, thousandths of a bar lost each time it was hit, and the ticks in a hundred it spent
    /// attacking, hit, standing, walking and jumping.
    pub fn line(&self) -> String {
        const TICKS_A_MINUTE: u64 = 3600;
        let a_minute = |count: u32| count as u64 * TICKS_A_MINUTE / self.fought_ticks.max(1) as u64;
        let in_a_hundred = |part: u32, whole: u32| part as u64 * 100 / whole.max(1) as u64;
        format!(
            "attacks {:>3} a minute, special {:>2}%, in the air {:>2}%, jumps {:>2} a minute, guards {:>2}%, loses {:>3} a hit, attacking {:>2}% of the time, hit {:>2}%, standing {:>2}%, walking {:>2}%, jumping {:>2}%",
            a_minute(self.attacks),
            in_a_hundred(self.special_attacks, self.attacks),
            in_a_hundred(self.air_attacks, self.attacks),
            a_minute(self.jumps),
            in_a_hundred(self.times_guarded, self.times_hit + self.times_guarded),
            self.life_lost / self.times_hit.max(1),
            in_a_hundred(self.attacking_ticks, self.fought_ticks),
            in_a_hundred(self.hit_ticks, self.fought_ticks),
            in_a_hundred(self.standing_ticks, self.fought_ticks),
            in_a_hundred(self.walking_ticks, self.fought_ticks),
            in_a_hundred(self.jumping_ticks, self.fought_ticks),
        )
    }

    /// The numbers themselves, in the order of its fields.
    pub fn columns(&self) -> [u32; PROFILE_COLUMNS] {
        [
            self.fought_ticks,
            self.attacks,
            self.special_attacks,
            self.air_attacks,
            self.jumps,
            self.times_hit,
            self.times_guarded,
            self.life_lost,
            self.attacking_ticks,
            self.hit_ticks,
            self.standing_ticks,
            self.walking_ticks,
            self.jumping_ticks,
            self.falls,
            self.falls_to_the_floor,
            self.air_recoveries,
            self.ground_recoveries,
            self.lying_ticks,
            self.get_hit_ticks,
            self.no_control_ticks,
        ]
    }
}

/// What is seen of one fall, from the tick a player is knocked off its feet until it is no
/// longer being hit and no longer lying down.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
struct FallSeen {
    under_way: bool,
    reached_the_floor: bool,
    recovered: bool,
    /// It was in a falling state on the last tick.
    was_falling: bool,
}

/// Watches one side of a match for its [`PlayProfile`].
#[derive(Default)]
pub struct ProfileWatch {
    profile: PlayProfile,
    was_attacking: bool,
    was_hit: bool,
    was_guarding: bool,
    last_state: i32,
    last_state_time: i32,
    last_life: i32,
    seen: bool,
    fall: FallSeen,
}

impl ProfileWatch {
    /// One tick of `player`, whose character's moves are `catalog`, is over. `fought` is
    /// whether a round is being fought.
    pub fn watch(&mut self, player: &Player, catalog: &MoveCatalog, fought: bool) {
        let state = player.state_number();
        let state_time = player.time();
        let life = player.life();
        if !fought || !self.seen {
            // A fall a round's end cuts short is over with the round.
            self.fall = FallSeen::default();
            self.was_attacking = false;
            self.was_hit = false;
            self.was_guarding = false;
            self.last_state = state;
            self.last_state_time = state_time;
            self.last_life = life;
            self.seen = true;
            if !fought {
                return;
            }
        }
        let profile = &mut self.profile;
        profile.fought_ticks += 1;
        let attacking = player.move_type() == MoveType::Attack;
        // A move cancelled into another, or into itself, is two attacks, though its player
        // never stopped attacking: the state of a move buttons lead to, gone into from
        // another state or begun again.
        let gone_into = state != self.last_state || state_time < self.last_state_time;
        let another_move =
            attacking && self.was_attacking && gone_into && catalog.moves().iter().any(|known| known.state == state);
        if attacking && !self.was_attacking || another_move {
            profile.attacks += 1;
            profile.air_attacks += (player.state_type() == StateType::Air) as u32;
            let special = catalog.moves().iter().any(|known| {
                known.state == state && matches!(known.role, MoveRole::Special | MoveRole::Projectile | MoveRole::Super)
            });
            profile.special_attacks += special as u32;
        }
        profile.jumps += (state == JUMP_START_STATE && self.last_state != JUMP_START_STATE) as u32;
        let guarding = GUARDED_HIT_STATES.contains(&state);
        let hit = player.move_type() == MoveType::BeingHit && !guarding;
        profile.times_guarded += (guarding && !self.was_guarding) as u32;
        profile.times_hit += (hit && !self.was_hit) as u32;
        profile.attacking_ticks += attacking as u32;
        profile.hit_ticks += hit as u32;
        let busy = attacking || hit || guarding;
        let in_the_air = player.state_type() == StateType::Air;
        profile.standing_ticks += (!busy && state == STAND_STATE && player.has_control()) as u32;
        profile.walking_ticks += (!busy && state == WALK_STATE) as u32;
        profile.jumping_ticks += (!busy && in_the_air) as u32;
        let being_hit = player.move_type() == MoveType::BeingHit;
        let lying_down = player.state_type() == StateType::LyingDown;
        profile.lying_ticks += lying_down as u32;
        profile.get_hit_ticks += being_hit as u32;
        profile.no_control_ticks += !player.has_control() as u32;
        let came_from = player.cells[cell::PREVIOUS_STATE_NUMBER];
        self.fall.watch(profile, state, came_from, being_hit, lying_down);
        if life < self.last_life {
            let lost = (self.last_life - life) as i64 * WHOLE_LIFE / player.life_maximum().max(1) as i64;
            profile.life_lost += lost as u32;
        }
        self.was_attacking = attacking;
        self.was_hit = hit;
        self.was_guarding = guarding;
        self.last_state = state;
        self.last_state_time = state_time;
        self.last_life = life;
    }

    pub fn profile(&self) -> PlayProfile {
        self.profile
    }
}

impl FallSeen {
    /// One tick of a player in `state`, which it came into from `came_from`: counts in
    /// `profile` a fall that begins, its reaching the floor and its recovery, each once for a
    /// fall.
    fn watch(&mut self, profile: &mut PlayProfile, state: i32, came_from: i32, being_hit: bool, lying_down: bool) {
        let falling = matches!(state, FALLING_STATE | TRIP_HIT_STATE);
        // Lying down is being on the floor whatever the state is numbered: some characters
        // hit the ground and lie in states of their own.
        let on_the_floor = lying_down || matches!(state, HIT_GROUND_STATE | LYING_DOWN_STATE);
        // Someone put on the floor without the common falling states, by a throw's states or
        // by its character's own, fell too: the fall is counted where it is first seen.
        if (falling || on_the_floor) && !self.under_way {
            *self = Self {
                under_way: true,
                ..Self::default()
            };
            profile.falls += 1;
        }
        if !self.under_way {
            return;
        }
        if on_the_floor && !self.reached_the_floor {
            self.reached_the_floor = true;
            profile.falls_to_the_floor += 1;
        }
        // A recovery is of a fall that hasn't reached the floor: getting up from it is none.
        let can_recover = !self.recovered && !self.reached_the_floor;
        // A recovery near the ground that is low enough lands within the tick: its player is
        // then seen past the state of recovering, having come from it.
        let through_the_ground_recovery = self.was_falling && came_from == GROUND_RECOVERY_STATE;
        let at_the_ground = state == GROUND_RECOVERY_STATE || through_the_ground_recovery;
        if can_recover && (at_the_ground || state == AIR_RECOVERY_STATE) {
            self.recovered = true;
            profile.air_recoveries += !at_the_ground as u32;
            profile.ground_recoveries += at_the_ground as u32;
        }
        self.was_falling = falling;
        // The stock recovery in the air is no get-hit state: the fall ends there.
        let in_a_recovery = state == GROUND_RECOVERY_STATE;
        if !(being_hit || lying_down || in_a_recovery) {
            self.under_way = false;
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The common state of being hit in the air, which a fall goes back into when it is
    /// hit again on the way down, and the one of getting up.
    const AIR_HIT_STATE: i32 = 5020;
    const GETTING_UP_STATE: i32 = 5120;

    /// A tick of a player: its state, whether its move type is being hit, and whether it is
    /// lying down.
    #[derive(Clone, Copy)]
    struct Tick {
        state: i32,
        being_hit: bool,
        lying_down: bool,
    }

    const STANDING: Tick = Tick {
        state: STAND_STATE,
        being_hit: false,
        lying_down: false,
    };
    /// Lying down, and no longer being hit.
    const GETTING_UP: Tick = Tick {
        state: GETTING_UP_STATE,
        being_hit: false,
        lying_down: true,
    };

    fn hit_in(state: i32) -> Tick {
        Tick {
            state,
            being_hit: true,
            lying_down: matches!(state, HIT_GROUND_STATE | LYING_DOWN_STATE),
        }
    }

    fn profile_of(ticks: &[Tick]) -> PlayProfile {
        let mut profile = PlayProfile::default();
        let mut fall = FallSeen::default();
        // The state before the one it is in: the fall's own, on the tick it is left.
        let (mut last, mut came_from) = (STAND_STATE, STAND_STATE);
        for tick in ticks {
            if tick.state != last {
                came_from = last;
                last = tick.state;
            }
            fall.watch(&mut profile, tick.state, came_from, tick.being_hit, tick.lying_down);
        }
        profile
    }

    fn recoveries(profile: &PlayProfile) -> u32 {
        profile.air_recoveries + profile.ground_recoveries
    }

    #[test]
    fn a_fall_to_the_floor_is_one_fall_that_reached_it_and_no_recovery() {
        let fall = [
            STANDING,
            hit_in(FALLING_STATE),
            hit_in(FALLING_STATE),
            hit_in(HIT_GROUND_STATE),
            hit_in(LYING_DOWN_STATE),
            GETTING_UP,
            STANDING,
        ];
        let profile = profile_of(&fall);
        assert_eq!((profile.falls, profile.falls_to_the_floor), (1, 1));
        assert_eq!(recoveries(&profile), 0);
    }

    #[test]
    fn a_recovery_that_lands_within_the_tick_is_seen_by_where_its_player_came_from() {
        // Low enough, a player goes through the state of recovering near the ground and is
        // seen in the one that follows, still counted as being hit.
        const LANDING_OF_THE_RECOVERY: i32 = GROUND_RECOVERY_STATE + 1;
        let mut profile = PlayProfile::default();
        let mut fall = FallSeen::default();
        fall.watch(&mut profile, FALLING_STATE, AIR_HIT_STATE, true, false);
        fall.watch(
            &mut profile,
            LANDING_OF_THE_RECOVERY,
            GROUND_RECOVERY_STATE,
            true,
            false,
        );
        fall.watch(
            &mut profile,
            LANDING_OF_THE_RECOVERY,
            GROUND_RECOVERY_STATE,
            true,
            false,
        );
        fall.watch(&mut profile, STAND_STATE, LANDING_OF_THE_RECOVERY, false, false);
        assert_eq!((profile.falls, profile.falls_to_the_floor), (1, 0));
        assert_eq!((profile.ground_recoveries, profile.air_recoveries), (1, 0));
    }

    #[test]
    fn a_fall_hit_again_on_the_way_down_is_still_one_fall() {
        let juggled = [
            hit_in(FALLING_STATE),
            hit_in(AIR_HIT_STATE),
            hit_in(FALLING_STATE),
            hit_in(HIT_GROUND_STATE),
            hit_in(LYING_DOWN_STATE),
            GETTING_UP,
            STANDING,
            hit_in(TRIP_HIT_STATE),
            hit_in(LYING_DOWN_STATE),
            STANDING,
        ];
        let profile = profile_of(&juggled);
        assert_eq!((profile.falls, profile.falls_to_the_floor), (2, 2));
    }

    #[test]
    fn a_recovery_is_counted_once_for_the_fall_it_ends_and_never_without_one() {
        let air = Tick {
            state: AIR_RECOVERY_STATE,
            being_hit: false,
            lying_down: false,
        };
        let recovered_in_the_air = [hit_in(FALLING_STATE), air, air, STANDING];
        let profile = profile_of(&recovered_in_the_air);
        assert_eq!((profile.falls, profile.falls_to_the_floor), (1, 0));
        assert_eq!((profile.air_recoveries, profile.ground_recoveries), (1, 0));
        let at_the_ground = [
            hit_in(FALLING_STATE),
            hit_in(GROUND_RECOVERY_STATE),
            hit_in(GROUND_RECOVERY_STATE),
            STANDING,
        ];
        let profile = profile_of(&at_the_ground);
        assert_eq!((profile.air_recoveries, profile.ground_recoveries), (0, 1));
        // The state of a recovery entered with no fall before it counts nothing.
        let profile = profile_of(&[STANDING, air, STANDING]);
        assert_eq!((profile.falls, recoveries(&profile)), (0, 0));
    }

    #[test]
    fn lying_down_in_a_state_of_the_characters_own_is_a_fall_that_reached_the_floor() {
        /// No common state: a character's own state of lying after a hit.
        const OWN_LYING_STATE: i32 = 7110;
        let lying = Tick {
            state: OWN_LYING_STATE,
            being_hit: true,
            lying_down: true,
        };
        let profile = profile_of(&[STANDING, hit_in(AIR_HIT_STATE), lying, lying, GETTING_UP, STANDING]);
        assert_eq!((profile.falls, profile.falls_to_the_floor), (1, 1));
    }

    #[test]
    fn someone_put_on_the_floor_without_the_falling_state_fell_too() {
        let thrown_down = [STANDING, hit_in(LYING_DOWN_STATE), GETTING_UP, STANDING];
        let profile = profile_of(&thrown_down);
        assert_eq!((profile.falls, profile.falls_to_the_floor), (1, 1));
        assert_eq!(recoveries(&profile), 0);
    }
}
