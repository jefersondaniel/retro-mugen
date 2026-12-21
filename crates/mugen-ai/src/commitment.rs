//! [`Commitment`]: what an opponent is seen to commit to, told from how it looks.
//!
//! Only what the screen shows is read: the state the opponent is seen in, whether it is on the
//! ground, and what its character's files say a state it is seen in hits with. What it meant to
//! do, and what it pressed, nobody is told.

use mugen_characters::{AttackKind, MoveCatalog};
use mugen_expressions::{MoveType, StateType};
use mugen_fight::is_common_guard_state;

use crate::BodySight;

/// All of a [`Distribution`]: 4096.
pub const CERTAIN: u32 = 4096;

/// How likely each [`Commitment`] is, in 4096ths, by its index.
pub type Distribution = [u16; Commitment::COUNT];

/// What an opponent commits to. The numbers are places in the tables kept for each.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Commitment {
    /// Nothing, for as long as was watched.
    Nothing = 0,
    Guard = 1,
    /// An attack on the ground that can be guarded standing.
    Strike = 2,
    /// An attack on the ground that has to be guarded crouching.
    Low = 3,
    /// Leaving the ground.
    Jump = 4,
    /// Something fired.
    Ranged = 5,
    Throw = 6,
}

impl Commitment {
    pub const COUNT: usize = 7;

    pub const ALL: [Commitment; Commitment::COUNT] = [
        Commitment::Nothing,
        Commitment::Guard,
        Commitment::Strike,
        Commitment::Low,
        Commitment::Jump,
        Commitment::Ranged,
        Commitment::Throw,
    ];

    /// Those an opponent on the ground answers a guarded attack with.
    pub const PUNISHING: [Commitment; 3] = [Commitment::Strike, Commitment::Low, Commitment::Throw];

    pub const fn index(self) -> usize {
        self as usize
    }

    pub const fn from_index(index: usize) -> Commitment {
        Commitment::ALL[index % Commitment::COUNT]
    }
}

/// Whether `body` is seen guarding.
pub fn is_guarding(body: &BodySight) -> bool {
    body.in_own_states && is_common_guard_state(body.state)
}

/// What an attack commits to, by what it is rather than by what its character's files call
/// it: something fired is ranged and a throw is a throw, wherever they are made and however
/// strong; any other attack made `in_the_air` comes down from a jump; on the ground, one that
/// has to be guarded crouching (`low`) is low, and the rest are strikes. Every brief, every
/// commitment watched and every move read is filed by this one rule.
pub const fn filed_as(kind: AttackKind, low: bool, in_the_air: bool) -> Commitment {
    match kind {
        AttackKind::Projectile => Commitment::Ranged,
        AttackKind::Throw => Commitment::Throw,
        AttackKind::Strike if in_the_air => Commitment::Jump,
        AttackKind::Strike if low => Commitment::Low,
        AttackKind::Strike => Commitment::Strike,
    }
}

/// What an attack in `state` commits to, as `catalog`, its character's, tells, for whoever
/// keeps apart whether it was begun in the air: a strike when the catalog doesn't know the
/// state.
pub fn attack_in(state: i32, catalog: &MoveCatalog) -> Commitment {
    match catalog.attack_in_state(state) {
        Some(attack) => filed_as(attack.kind, attack.must_be_guarded_low(), false),
        None => Commitment::Strike,
    }
}

/// What the opponent began to commit to between two ticks it was seen on, one after the other.
/// `None` when it began nothing new. `catalog` is its own character's.
pub fn commitment_begun(before: &BodySight, now: &BodySight, catalog: &MoveCatalog) -> Option<Commitment> {
    if !now.in_own_states || now.move_type == MoveType::BeingHit {
        return None;
    }
    if is_guarding(now) {
        return (!is_guarding(before)).then_some(Commitment::Guard);
    }
    let was_in_the_air = before.state_type == StateType::Air;
    let in_the_air = now.state_type == StateType::Air;
    if now.move_type == MoveType::Attack {
        let began_attacking = before.move_type != MoveType::Attack;
        // One move may run through several states: only a state buttons lead to starts another.
        let new_move = before.state != now.state && catalog.moves().iter().any(|profile| profile.state == now.state);
        if !(began_attacking || new_move) {
            return None;
        }
        if was_in_the_air {
            // What it does up there is part of having jumped.
            return None;
        }
        return Some(attack_in(now.state, catalog));
    }
    let was_hit = before.move_type == MoveType::BeingHit;
    let was_attacking = before.move_type == MoveType::Attack;
    (in_the_air && !was_in_the_air && !was_hit && !was_attacking).then_some(Commitment::Jump)
}

/// What the opponent began between two ticks it was seen on, one after the other, while it
/// stays up in the air ([`Situation::they_are_aloft`](crate::Situation)), which
/// [`commitment_begun`] takes for part of having jumped: an attack it sets about up there, filed
/// as one made in the air is. `None` when it began no attack.
pub fn begun_staying_up(before: &BodySight, now: &BodySight, catalog: &MoveCatalog) -> Option<Commitment> {
    let attacking = |body: &BodySight| body.in_own_states && body.move_type == MoveType::Attack;
    let new_move = before.state != now.state && catalog.moves().iter().any(|profile| profile.state == now.state);
    if !attacking(now) || (attacking(before) && !new_move) {
        return None;
    }
    Some(match catalog.attack_in_state(now.state) {
        Some(attack) => filed_as(attack.kind, attack.must_be_guarded_low(), true),
        None => Commitment::Jump,
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    fn body(state: i32, state_type: StateType, move_type: MoveType) -> BodySight {
        BodySight {
            state,
            state_type,
            move_type,
            ..BodySight::default()
        }
    }

    #[test]
    fn leaving_the_ground_is_a_jump_and_what_follows_in_the_air_is_not_another() {
        let catalog = MoveCatalog::empty();
        let standing = body(0, StateType::Standing, MoveType::Idle);
        let rising = body(50, StateType::Air, MoveType::Idle);
        let kicking = body(600, StateType::Air, MoveType::Attack);
        assert_eq!(commitment_begun(&standing, &rising, &catalog), Some(Commitment::Jump));
        assert_eq!(commitment_begun(&rising, &rising, &catalog), None);
        assert_eq!(commitment_begun(&rising, &kicking, &catalog), None);
    }

    #[test]
    fn an_attack_nothing_is_known_of_is_a_strike() {
        let catalog = MoveCatalog::empty();
        let standing = body(0, StateType::Standing, MoveType::Idle);
        let punching = body(200, StateType::Standing, MoveType::Attack);
        assert_eq!(
            commitment_begun(&standing, &punching, &catalog),
            Some(Commitment::Strike)
        );
        assert_eq!(commitment_begun(&punching, &punching, &catalog), None);
    }

    #[test]
    fn a_move_is_filed_by_what_it_is() {
        // A super that fires is something fired, made on the ground or in the air, and a throw
        // is a throw wherever it is made.
        assert_eq!(filed_as(AttackKind::Projectile, false, false), Commitment::Ranged);
        assert_eq!(filed_as(AttackKind::Projectile, true, true), Commitment::Ranged);
        assert_eq!(filed_as(AttackKind::Throw, false, true), Commitment::Throw);
        // A strike made in the air comes down from a jump, however it is guarded; on the
        // ground, one guarded only crouching is low, whatever its level.
        assert_eq!(filed_as(AttackKind::Strike, true, true), Commitment::Jump);
        assert_eq!(filed_as(AttackKind::Strike, true, false), Commitment::Low);
        assert_eq!(filed_as(AttackKind::Strike, false, false), Commitment::Strike);
    }

    #[test]
    fn what_stays_up_begins_attacks_from_up_there() {
        let catalog = MoveCatalog::empty();
        let hovering = body(910, StateType::Air, MoveType::Idle);
        let kicking = body(600, StateType::Air, MoveType::Attack);
        assert_eq!(begun_staying_up(&hovering, &kicking, &catalog), Some(Commitment::Jump));
        assert_eq!(begun_staying_up(&kicking, &kicking, &catalog), None);
        assert_eq!(begun_staying_up(&hovering, &hovering, &catalog), None);
    }

    #[test]
    fn guarding_begins_once() {
        let catalog = MoveCatalog::empty();
        let standing = body(0, StateType::Standing, MoveType::Idle);
        let guarding = body(130, StateType::Standing, MoveType::Idle);
        let still_guarding = body(150, StateType::Standing, MoveType::Idle);
        assert_eq!(
            commitment_begun(&standing, &guarding, &catalog),
            Some(Commitment::Guard)
        );
        assert_eq!(commitment_begun(&guarding, &still_guarding, &catalog), None);
    }

    /// Files number states of their own between the common ones, attacks among them.
    #[test]
    fn a_characters_own_state_between_the_guard_states_is_no_guard() {
        for state in [123, 147] {
            assert!(
                !is_guarding(&body(state, StateType::Standing, MoveType::Attack)),
                "{state}"
            );
            assert!(
                !is_guarding(&body(state, StateType::Standing, MoveType::Idle)),
                "{state}"
            );
        }
        assert!(is_guarding(&body(131, StateType::Crouching, MoveType::Idle)));
    }

    #[test]
    fn someone_thrown_or_knocked_into_the_air_commits_to_nothing() {
        let catalog = MoveCatalog::empty();
        let standing = body(0, StateType::Standing, MoveType::Idle);
        let launched = body(5030, StateType::Air, MoveType::BeingHit);
        let falling = body(5050, StateType::Air, MoveType::Idle);
        let thrown = BodySight {
            in_own_states: false,
            ..body(820, StateType::Air, MoveType::Idle)
        };
        assert_eq!(commitment_begun(&standing, &launched, &catalog), None);
        assert_eq!(commitment_begun(&launched, &falling, &catalog), None);
        assert_eq!(commitment_begun(&standing, &thrown, &catalog), None);
    }
}
