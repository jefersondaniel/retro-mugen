//! [`ApproachPlan`]: coming in on an enemy that keeps firing from out of reach, as one purpose
//! held across decisions rather than argued afresh at each.
//!
//! An enemy that fires again and again from across the screen is only got at by walking in,
//! guarding what comes on the way, and walking again. Weighed one decision at a time, a step in
//! is worth little against waiting where nothing reaches, and the player that waits is never
//! nearer. So the purpose is taken up once the enemy has pressed it [`PRESSURE_COUNT`] times
//! within [`PRESSURE_SPAN_TICKS`] and the player, free on the ground, stands out of the reach of
//! its destination: the farthest any attack of its own that hits with its body reaches from a
//! standstill, of those a decision would find it can make standing free with the power it has,
//! whose reach was measured or read and whose buttons are known to make it. A character with
//! no such attack has nowhere to go and never takes it up. Nothing is taken up while its player
//! can't act, and the time it is held runs only while it can. While held: walk in; when something is seen that lands before the
//! next decision, guard it the way it has to be guarded, then walk again. No attack is set
//! about from out of reach and waiting isn't weighed against walking; within reach, ordinary
//! decisions take over, its shots among them.
//!
//! Pressure is counted by when it was seen to begin. Each firing is one: noted as its
//! commitment comes into the ring of what the enemy began, on the tick read then, which is the
//! tick it began on as the level sees it. A hit by what the enemy fired, put down to that alone
//! by what was seen, is the same firing: it counts only when no firing that began on the same
//! tick was counted, as when its firing was never seen begin.
//!
//! A hit by what the enemy fired holds the purpose up rather than ending it: once what dealt it
//! is read, as late as the level reads everything, it goes on from the next decision its player
//! can make. Any other hit, a hit nothing alone was seen to deal, being put on the floor, the enemy
//! stopping firing or coming in itself, another enemy faced, and [`MOST_HELD_TICKS`] all end it.
//! Running out of time needs new firing to take it up again.
//!
//! The level's limits stay what they are: the threat is what the level sees, as late as it
//! sees it, decided on at the level's interval; and a guard is held only in a spell in which
//! defending occurs to it, as every guard is. No number here differs between levels.

use mugen_characters::{AttackKind, MoveCatalog, MoveRole, RehearsedMove, Stance};

use crate::move_watch::{StrikeBy, StrikeNote};
use crate::planner::way_standing_free;
use crate::{Commitment, CommitmentsSeen, Difficulty, EnemyIdentity, MoveExperiences, WayVerdicts, COMMITMENTS_KEPT};

/// How many times the enemy has to have pressed the player, and within how many of the
/// player's ticks, for it to be pressure: twice is the least that repeats, and four seconds is
/// more than a shooter is seen to take between two shots. A starting policy.
pub const PRESSURE_COUNT: usize = 2;
pub const PRESSURE_SPAN_TICKS: u32 = 240;
/// The longest the purpose is held, in ticks its player could act: ten seconds, more than
/// walking across a wide stage takes with a guard for each shot on the way.
pub const MOST_HELD_TICKS: u32 = 600;

/// Where coming in on an enemy that keeps firing goes, for a player of `mine` with `power` and
/// a body whose `front` is that far from its axis, that fared with its moves as `experiences`
/// says, deciding as `difficulty` does: as far as the farthest-reaching attack of its own that
/// hits with its body reaches from a standstill, of those a decision would find it can make
/// standing free on the ground with that power, whose reach was measured or read, and whose
/// buttons are known to make it. A move that carries its player on is sure only as far as it
/// reaches as it starts, and one made only with the opponent near only from as near as that.
/// `None` for a character with none: nowhere to go.
pub fn approach_destination(
    mine: &MoveCatalog,
    verdicts: &WayVerdicts,
    experiences: &MoveExperiences,
    power: i32,
    front: i32,
    difficulty: &Difficulty,
) -> Option<i32> {
    let measured = mine.measurements();
    mine.moves()
        .iter()
        .enumerate()
        .filter_map(|(index, profile)| {
            let attack = mine.attack_of(profile)?;
            let index = index as u16;
            let with_the_body = attack.kind != AttackKind::Projectile && profile.stance != Stance::Air;
            // Buttons its rehearsal saw lead to another move's state make that one, until this
            // fight has seen them make this.
            let elsewhere =
                measured.outcome_of(index) == RehearsedMove::DidNotComeOut && experiences.of(index).accepted == 0;
            let sure = with_the_body && profile.role != MoveRole::Utility && attack.known.reach && !elsewhere;
            let way = way_standing_free(mine, profile, power, difficulty, verdicts).filter(|_| sure)?;
            // Its triggers' distance counts from one body's front to the other's.
            let near = way.body_within().map_or(attack.reach.front, |within| front + within);
            Some(attack.reach.front.min(near))
        })
        .max()
}

/// What changed of the purpose, for whoever keeps a record of the match.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub enum ApproachChange {
    #[default]
    None,
    /// Taken up: the enemy kept firing and the player's destination is out of reach.
    TakenUp,
    /// Held up: what the enemy fired, it seems, hit its player.
    Interrupted,
    /// Going on: the hit that held it up was what the enemy fired.
    Resumed,
    /// Given up, arrived: its destination's attack reaches now.
    Arrived,
    /// Given up: its player was hit by something else, or by what nothing alone was seen to
    /// deal.
    Hit,
    /// Given up: its player was knocked down.
    KnockedDown,
    /// Given up: the enemy hasn't fired lately.
    FiringStopped,
    /// Given up: no attack of its own is sure any more to reach and to come out of its
    /// buttons, so it has nowhere to go.
    NoDestination,
    /// Given up: the enemy comes in itself.
    TheyComeIn,
    /// Given up: another enemy is faced.
    AnotherEnemy,
    /// Given up: held as long as it may be.
    TooLong,
}

/// What a decision does with the purpose.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum ApproachStep {
    /// Not held, or held up: the decision is made as any other.
    Free,
    /// Held: walk in.
    Walk,
    /// Held: guard what is seen coming.
    Guard,
}

/// The purpose, and the sightings it is taken up by.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct ApproachPlan {
    /// The enemy its sightings are of, and the purpose is held for.
    enemy: EnemyIdentity,
    /// The ticks the last times that enemy pressed the player began on, newest first; 0 for
    /// none.
    pressed_at: [u32; PRESSURE_COUNT],
    /// How many of that enemy's commitments had been seen when they were last looked at, the
    /// tick the newest of them began on, and whether it was counted as a firing: an attack is
    /// put in the ring as it begins, and found to be a firing only once what it fired is seen.
    looked_at: u32,
    newest_began: u32,
    newest_counted: bool,
    /// The tick of the last strike on its player taken in.
    strike_taken_at: u32,
    /// Whether it is held, and for how many ticks its player could act since it was taken up:
    /// time it can do nothing in isn't time spent coming in.
    held: bool,
    held_for: u32,
    /// Whether its player lay on the floor on the last tick taken in, for telling the tick it
    /// was put there.
    lying: bool,
    /// The tick a hit held it up on, while what dealt it isn't read yet; 0 while it isn't.
    held_up_at: u32,
    /// What last changed, and how many changes there were: for whoever keeps a record.
    pub last_change: ApproachChange,
    pub changes: u32,
}

/// What its player's tick shows that the purpose goes by: taken in on every tick, since no
/// decision is made while its player can do nothing.
#[derive(Clone, Copy, Debug)]
pub struct ApproachTick<'a> {
    pub tick: u32,
    pub enemy: EnemyIdentity,
    pub committed: Option<&'a CommitmentsSeen>,
    /// The tick read of the enemies, and the last strike read on its player.
    pub read_to: u32,
    pub strike: StrikeNote,
    /// A hit reached its player on this tick, and it wasn't guarding.
    pub struck: bool,
    /// Its player lies on the floor on this tick; it could walk on it.
    pub lying: bool,
    pub can_act: bool,
}

/// What a decision knows that the purpose goes by.
#[derive(Clone, Copy, Debug)]
pub struct ApproachSight {
    pub tick: u32,
    pub enemy: EnemyIdentity,
    /// How far the enemy's body is, and how far its destination's attack reaches: `None` for a
    /// character with no attack that is sure to reach and to come out of its buttons.
    pub gap: i32,
    pub destination: Option<i32>,
    /// Its player can walk: it has control, standing or crouching. Nothing is taken up while
    /// it can't.
    pub free_on_the_ground: bool,
    /// The enemy is seen coming nearer along the ground.
    pub they_come_in: bool,
    /// Something is seen that lands before the next decision.
    pub lands_before_next: bool,
    /// Defending occurs to it in this spell.
    pub defends: bool,
}

impl ApproachPlan {
    /// Whether the purpose is held, held up or not.
    pub fn is_held(&self) -> bool {
        self.held
    }

    /// Whether a hit holds it up.
    pub fn is_held_up(&self) -> bool {
        self.held_up_at != 0
    }

    /// The ticks the last times its enemy pressed the player began on, newest first.
    pub fn pressed_at(&self) -> [u32; PRESSURE_COUNT] {
        self.pressed_at
    }

    /// Takes in one tick of its player's: what the enemy was seen to begin, what struck its
    /// player, and its player being hit or put on the floor.
    pub fn take_in(&mut self, seen: &ApproachTick) {
        if seen.enemy != self.enemy {
            self.face(seen.enemy, seen.committed);
        }
        self.look_at(seen);
        self.take_in_the_strike(seen.strike);
        let knocked_down = seen.lying && !self.lying;
        self.lying = seen.lying;
        if !self.is_held() {
            return;
        }
        if knocked_down {
            return self.give_up(ApproachChange::KnockedDown);
        }
        if seen.can_act && !self.is_held_up() {
            self.held_for = self.held_for.saturating_add(1);
        }
        if seen.struck && !self.is_held_up() {
            self.held_up_at = seen.tick.max(1);
            self.change(ApproachChange::Interrupted);
        }
        // What dealt the hit is read once the tick it came on is: as late as the level reads.
        if self.is_held_up() && seen.read_to >= self.held_up_at {
            let note = seen.strike;
            let by_its_firing = matches!(note.by, StrikeBy::Fired { maker, .. } if maker == self.enemy);
            if note.at >= self.held_up_at && (note.guarded || by_its_firing) {
                self.held_up_at = 0;
                self.change(ApproachChange::Resumed);
            } else {
                self.give_up(ApproachChange::Hit);
            }
        }
    }

    /// Takes in what is known at a decision, takes the purpose up or gives it up, and says what
    /// the decision does with it.
    pub fn step(&mut self, sight: &ApproachSight) -> ApproachStep {
        if sight.enemy != self.enemy {
            self.face(sight.enemy, None);
        }
        let Some(reach) = sight.destination else {
            // Nowhere to go: nothing is taken up, and nothing walks on for its sake.
            if self.is_held() {
                self.give_up(ApproachChange::NoDestination);
            }
            return ApproachStep::Free;
        };
        let within = sight.gap <= reach;
        let pressed = self.under_pressure(sight.tick);
        if self.held {
            let ended = if within {
                Some(ApproachChange::Arrived)
            } else if !pressed {
                Some(ApproachChange::FiringStopped)
            } else if sight.they_come_in {
                Some(ApproachChange::TheyComeIn)
            } else if self.held_for >= MOST_HELD_TICKS {
                // Only firing seen from here on takes it up again.
                self.pressed_at = [0; PRESSURE_COUNT];
                Some(ApproachChange::TooLong)
            } else {
                None
            };
            if let Some(why) = ended {
                self.give_up(why);
                return ApproachStep::Free;
            }
        } else {
            if !pressed || within || sight.they_come_in || !sight.free_on_the_ground {
                return ApproachStep::Free;
            }
            self.held = true;
            self.held_for = 0;
            self.change(ApproachChange::TakenUp);
        }
        if self.is_held_up() || !sight.free_on_the_ground {
            return ApproachStep::Free;
        }
        if sight.lands_before_next && sight.defends {
            ApproachStep::Guard
        } else {
            ApproachStep::Walk
        }
    }

    /// Faces `enemy`, whose ring of commitments is `committed`: what was seen of one enemy says
    /// nothing of another, and what its ring held already began on ticks nobody noted.
    fn face(&mut self, enemy: EnemyIdentity, committed: Option<&CommitmentsSeen>) {
        let was_held = self.is_held();
        *self = Self {
            enemy,
            looked_at: committed.map_or(0, CommitmentsSeen::recorded),
            lying: self.lying,
            last_change: self.last_change,
            changes: self.changes,
            ..Self::default()
        };
        if was_held {
            self.change(ApproachChange::AnotherEnemy);
        }
    }

    /// Counts each firing that came into the enemy's ring since it was last looked at, as
    /// beginning on the tick read now: commitments go in as they are seen to begin. And the
    /// newest, when it was an attack found only now to fire.
    fn look_at(&mut self, seen: &ApproachTick) {
        let Some(committed) = seen.committed else {
            return;
        };
        let recorded = committed.recorded();
        let new = recorded.wrapping_sub(self.looked_at).min(COMMITMENTS_KEPT as u32) as usize;
        self.looked_at = recorded;
        for (place, begun) in committed.newest_first().take(new).enumerate() {
            let fires = begun.kind == Commitment::Ranged;
            if fires {
                self.pressed(seen.read_to);
            }
            if place == 0 {
                self.newest_began = seen.read_to;
                self.newest_counted = fires;
            }
        }
        let newest_fires = committed
            .newest_first()
            .next()
            .is_some_and(|newest| newest.kind == Commitment::Ranged);
        if new == 0 && newest_fires && !self.newest_counted && self.newest_began != 0 {
            self.newest_counted = true;
            self.pressed(self.newest_began);
        }
    }

    /// Counts a hit, or a guard, by what the enemy fired, unless the firing it came of was
    /// counted already: a firing and the hit of what it fired are one time the enemy pressed.
    fn take_in_the_strike(&mut self, note: StrikeNote) {
        if note.at <= self.strike_taken_at {
            return;
        }
        self.strike_taken_at = note.at;
        if let StrikeBy::Fired { maker, began } = note.by {
            if maker == self.enemy && !self.pressed_at.contains(&began.max(1)) {
                self.pressed(began);
            }
        }
    }

    /// The enemy pressed the player in something that began on `began`.
    fn pressed(&mut self, began: u32) {
        self.pressed_at.copy_within(0..PRESSURE_COUNT - 1, 1);
        self.pressed_at[0] = began.max(1);
    }

    /// Whether the enemy pressed the player [`PRESSURE_COUNT`] times within the last
    /// [`PRESSURE_SPAN_TICKS`] before `tick`.
    fn under_pressure(&self, tick: u32) -> bool {
        self.pressed_at
            .iter()
            .all(|at| *at != 0 && tick.wrapping_sub(*at) <= PRESSURE_SPAN_TICKS)
    }

    fn give_up(&mut self, why: ApproachChange) {
        self.held = false;
        self.held_for = 0;
        self.held_up_at = 0;
        self.change(why);
    }

    fn change(&mut self, why: ApproachChange) {
        self.last_change = why;
        self.changes = self.changes.wrapping_add(1);
    }

    pub fn fold(&self, mut fold: impl FnMut(u32)) {
        self.enemy.fold(&mut fold);
        for at in self.pressed_at {
            fold(at);
        }
        fold(self.looked_at);
        fold(self.newest_began);
        fold(self.newest_counted as u32);
        fold(self.strike_taken_at);
        fold(self.held as u32 | (self.lying as u32) << 1);
        fold(self.held_for);
        fold(self.held_up_at);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::{CommittedMove, MoveKey};

    const SHOOTER: EnemyIdentity = EnemyIdentity::new(0, 1);
    const SOMEONE_ELSE: EnemyIdentity = EnemyIdentity::new(1, 1);
    /// Ticks between two decisions here, and between two shots.
    const DECISION_TICKS: u32 = 8;
    const BETWEEN_SHOTS: u32 = 100;
    /// How late the level of these tests reads the enemy.
    const DELAY: u32 = 20;
    /// Where its strike reaches, and where its shot does; how far it stands.
    const STRIKE_REACH: i32 = 120;
    const SHOT_REACH: i32 = 400;
    const FAR: i32 = 600;

    /// A player and the shooter it faces, tick by tick.
    struct Fight {
        plan: ApproachPlan,
        seen: CommitmentsSeen,
        strike: StrikeNote,
        tick: u32,
    }

    impl Fight {
        fn new() -> Self {
            let mut fight = Self {
                plan: ApproachPlan::default(),
                seen: CommitmentsSeen::default(),
                strike: StrikeNote::default(),
                tick: DELAY + 1,
            };
            fight.tick_on(false, false);
            fight
        }

        /// One tick, its player struck or lying on the floor on it as said.
        fn tick_on(&mut self, struck: bool, lying: bool) {
            self.tick_acting(struck, lying, !struck && !lying);
        }

        /// One tick, its player able to act on it or not as said.
        fn tick_acting(&mut self, struck: bool, lying: bool, can_act: bool) {
            self.tick += 1;
            self.plan.take_in(&ApproachTick {
                tick: self.tick,
                enemy: SHOOTER,
                committed: Some(&self.seen),
                read_to: self.read_to(),
                strike: self.strike,
                struck,
                lying,
                can_act,
            });
        }

        fn read_to(&self) -> u32 {
            self.tick - DELAY
        }

        fn ticks(&mut self, count: u32) {
            for _ in 0..count {
                self.tick_on(false, false);
            }
        }

        /// The shooter is read beginning to fire, on the tick read next.
        fn fires(&mut self) {
            self.seen.note(CommittedMove {
                identity: MoveKey::of_body(1000, 1000),
                kind: Commitment::Ranged,
                ..CommittedMove::default()
            });
            self.tick_on(false, false);
        }

        /// A strike on its player is read on the tick read next, dealt as `by` says.
        fn strike_read(&mut self, by: StrikeBy, guarded: bool) {
            self.strike = StrikeNote {
                at: self.read_to() + 1,
                by,
                guarded,
            };
            self.tick_on(false, false);
        }

        fn decide(&mut self, gap: i32, destination: Option<i32>) -> ApproachStep {
            self.decide_free(gap, destination, true)
        }

        fn decide_free(&mut self, gap: i32, destination: Option<i32>, free_on_the_ground: bool) -> ApproachStep {
            self.plan.step(&ApproachSight {
                tick: self.tick,
                enemy: SHOOTER,
                gap,
                destination,
                free_on_the_ground,
                they_come_in: false,
                lands_before_next: false,
                defends: true,
            })
        }

        /// The shooter fired twice, a shot apart, and the player stands far out of reach.
        fn held() -> Self {
            let mut fight = Self::new();
            fight.fires();
            fight.ticks(BETWEEN_SHOTS);
            fight.fires();
            assert_eq!(fight.decide(FAR, Some(STRIKE_REACH)), ApproachStep::Walk);
            assert_eq!(fight.plan.last_change, ApproachChange::TakenUp);
            fight
        }
    }

    #[test]
    fn it_is_taken_up_only_by_repeated_firing_out_of_reach() {
        let mut fight = Fight::new();
        fight.fires();
        assert_eq!(fight.decide(FAR, Some(STRIKE_REACH)), ApproachStep::Free, "once");
        fight.ticks(PRESSURE_SPAN_TICKS + 1);
        fight.fires();
        assert_eq!(
            fight.decide(FAR, Some(STRIKE_REACH)),
            ApproachStep::Free,
            "too far apart"
        );
        fight.fires();
        assert_eq!(
            fight.decide(STRIKE_REACH, Some(STRIKE_REACH)),
            ApproachStep::Free,
            "in reach"
        );
        assert_eq!(fight.decide(FAR, Some(STRIKE_REACH)), ApproachStep::Walk);
    }

    #[test]
    fn a_character_with_no_sure_strike_never_takes_it_up() {
        let mut fight = Fight::new();
        fight.fires();
        fight.ticks(BETWEEN_SHOTS);
        fight.fires();
        assert_eq!(fight.decide(FAR, None), ApproachStep::Free);
        assert!(!fight.plan.is_held());
        assert_eq!(fight.plan.changes, 0);
    }

    #[test]
    fn it_ends_within_a_strikes_reach_and_not_within_a_shots() {
        let mut fight = Fight::held();
        // Where its shot would reach, it goes on.
        assert_eq!(fight.decide(SHOT_REACH, Some(STRIKE_REACH)), ApproachStep::Walk);
        assert_eq!(fight.decide(STRIKE_REACH, Some(STRIKE_REACH)), ApproachStep::Free);
        assert_eq!(fight.plan.last_change, ApproachChange::Arrived);
    }

    #[test]
    fn it_walks_between_threats_and_guards_one_only_when_it_defends() {
        let mut fight = Fight::held();
        let coming = |defends: bool| ApproachSight {
            tick: fight.tick,
            enemy: SHOOTER,
            gap: FAR,
            destination: Some(STRIKE_REACH),
            free_on_the_ground: true,
            they_come_in: false,
            lands_before_next: true,
            defends,
        };
        let (defending, not_defending) = (coming(true), coming(false));
        assert_eq!(fight.plan.step(&defending), ApproachStep::Guard);
        assert_eq!(fight.plan.step(&not_defending), ApproachStep::Walk, "no more willing");
        assert_eq!(fight.decide(FAR, Some(STRIKE_REACH)), ApproachStep::Walk);
    }

    #[test]
    fn a_hit_by_what_the_enemy_fired_holds_it_up_and_it_goes_on_once_that_is_read() {
        let mut fight = Fight::held();
        let struck_at = fight.tick + 1;
        fight.tick_on(true, false);
        assert!(fight.plan.is_held_up());
        assert_eq!(fight.decide(FAR, Some(STRIKE_REACH)), ApproachStep::Free);
        // Until the tick it was struck on is read, nothing is known of what dealt it.
        while fight.read_to() + 1 < struck_at {
            fight.tick_on(false, false);
        }
        assert!(fight.plan.is_held_up());
        let began = fight.plan.pressed_at()[0];
        fight.strike_read(StrikeBy::Fired { maker: SHOOTER, began }, false);
        assert!(!fight.plan.is_held_up());
        assert_eq!(fight.plan.last_change, ApproachChange::Resumed);
        assert_eq!(fight.decide(FAR, Some(STRIKE_REACH)), ApproachStep::Walk);
    }

    #[test]
    fn a_hit_by_anything_else_ends_it_and_so_does_a_knock_down() {
        for by in [
            StrikeBy::Body,
            StrikeBy::Unattributed,
            StrikeBy::Fired {
                maker: SOMEONE_ELSE,
                began: 1,
            },
        ] {
            let mut fight = Fight::held();
            let struck_at = fight.tick + 1;
            fight.tick_on(true, false);
            while fight.read_to() + 1 < struck_at {
                fight.tick_on(false, false);
            }
            fight.strike_read(by, false);
            assert!(!fight.plan.is_held(), "{by:?}");
            assert_eq!(fight.plan.last_change, ApproachChange::Hit, "{by:?}");
        }
        let mut fight = Fight::held();
        fight.tick_on(false, true);
        assert_eq!(fight.plan.last_change, ApproachChange::KnockedDown);
    }

    #[test]
    fn nothing_is_taken_up_while_its_player_lies_down_and_a_knock_down_ends_it_once() {
        let mut fight = Fight::held();
        fight.tick_on(false, true);
        let changes = fight.plan.changes;
        assert_eq!(fight.plan.last_change, ApproachChange::KnockedDown);
        for _ in 0..DECISION_TICKS {
            fight.tick_on(false, true);
            assert_eq!(
                fight.decide_free(FAR, Some(STRIKE_REACH), false),
                ApproachStep::Free,
                "lying down"
            );
        }
        assert!(!fight.plan.is_held());
        assert_eq!(fight.plan.changes, changes, "one knock-down, one change");
        // Up again and free, it is taken up while the firing goes on.
        fight.tick_on(false, false);
        assert_eq!(fight.decide(FAR, Some(STRIKE_REACH)), ApproachStep::Walk);
        assert_eq!(fight.plan.last_change, ApproachChange::TakenUp);
        // Lying on from before, a fresh purpose isn't ended: only being put there ends it.
        let mut fight = Fight::held();
        fight.tick_on(false, false);
        assert!(fight.plan.is_held());
    }

    #[test]
    fn the_time_held_runs_only_while_its_player_can_act() {
        let mut fight = Fight::held();
        // As long as it may be held, but unable to act, as while a guard holds it: none of it
        // counts.
        for _ in 0..MOST_HELD_TICKS {
            fight.tick_acting(false, false, false);
        }
        fight.fires();
        fight.fires();
        assert_eq!(fight.decide(FAR, Some(STRIKE_REACH)), ApproachStep::Walk);
        assert!(fight.plan.is_held());
        // Able to act, it counts.
        fight.ticks(MOST_HELD_TICKS);
        fight.fires();
        fight.fires();
        assert_eq!(fight.decide(FAR, Some(STRIKE_REACH)), ApproachStep::Free);
        assert_eq!(fight.plan.last_change, ApproachChange::TooLong);
    }

    #[test]
    fn a_firing_is_timed_by_when_it_was_seen_to_begin() {
        let mut fight = Fight::new();
        fight.fires();
        // It began on the tick read then, the level's delay before the player's own.
        assert_eq!(fight.plan.pressed_at()[0], fight.read_to());
        // An attack found only later to fire is timed at its beginning.
        fight.seen.note(CommittedMove {
            identity: MoveKey::of_body(1100, 1100),
            kind: Commitment::Strike,
            ..CommittedMove::default()
        });
        fight.tick_on(false, false);
        let began = fight.read_to();
        fight.ticks(3);
        fight.seen.newest_if(fight.seen.recorded()).expect("the newest").kind = Commitment::Ranged;
        fight.tick_on(false, false);
        assert_eq!(
            fight.plan.pressed_at()[0],
            began,
            "three ticks late, timed at its beginning"
        );
    }

    #[test]
    fn a_firing_and_its_hit_count_once_and_a_hit_whose_firing_was_unseen_counts() {
        let mut fight = Fight::new();
        fight.fires();
        let began = fight.plan.pressed_at()[0];
        fight.ticks(DECISION_TICKS);
        fight.strike_read(StrikeBy::Fired { maker: SHOOTER, began }, true);
        assert_eq!(fight.plan.pressed_at(), [began, 0], "one time pressed");
        fight.ticks(BETWEEN_SHOTS);
        let unseen = fight.read_to() - DECISION_TICKS;
        fight.strike_read(
            StrikeBy::Fired {
                maker: SHOOTER,
                began: unseen,
            },
            false,
        );
        assert_eq!(fight.plan.pressed_at(), [unseen, began]);
        assert_eq!(fight.decide(FAR, Some(STRIKE_REACH)), ApproachStep::Walk);
    }

    #[test]
    fn it_ends_when_the_firing_stops_when_they_come_in_and_after_its_bound() {
        let mut fight = Fight::held();
        fight.ticks(PRESSURE_SPAN_TICKS);
        assert_eq!(fight.decide(FAR, Some(STRIKE_REACH)), ApproachStep::Free);
        assert_eq!(fight.plan.last_change, ApproachChange::FiringStopped);

        let mut fight = Fight::held();
        let coming_in = ApproachSight {
            tick: fight.tick,
            enemy: SHOOTER,
            gap: FAR,
            destination: Some(STRIKE_REACH),
            free_on_the_ground: true,
            they_come_in: true,
            lands_before_next: false,
            defends: true,
        };
        assert_eq!(fight.plan.step(&coming_in), ApproachStep::Free);
        assert_eq!(fight.plan.last_change, ApproachChange::TheyComeIn);

        let mut fight = Fight::held();
        let taken_up = fight.tick;
        while fight.tick < taken_up + MOST_HELD_TICKS {
            fight.ticks(DECISION_TICKS);
            if fight.tick % BETWEEN_SHOTS < DECISION_TICKS {
                fight.fires();
            }
            fight.decide(FAR, Some(STRIKE_REACH));
        }
        assert_eq!(fight.plan.last_change, ApproachChange::TooLong);
        assert_eq!(
            fight.decide(FAR, Some(STRIKE_REACH)),
            ApproachStep::Free,
            "needs new firing"
        );
    }
}
