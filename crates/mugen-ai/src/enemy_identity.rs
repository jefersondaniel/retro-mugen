//! [`EnemyIdentity`]: which enemy a computer player is shown, as a name it can only compare.
//!
//! The opponent a fight shows a computer player can become another from one tick to the next:
//! the nearest of two enemies, or the next member of a team that fights in turns. Whoever
//! shows it its opponent names each enemy, and the name stays the same for as long as that
//! enemy is in the fight, whoever else is shown in between. What a computer player keeps of an
//! enemy it keeps under that name, so that nothing kept of one is ever taken to be of another.
//!
//! The name is made outside this crate and says nothing here: a computer player can ask
//! whether two are the same, and no more. It learns nothing of how a fight is seated from it.

/// What marks a name as someone's: without it the number is [`EnemyIdentity::NOBODY`]'s.
const SOMEONE: u32 = 1 << 24;
/// Where the place is written in the number, above the incarnation.
const PLACE_SHIFT: u32 = 16;

/// The name of one enemy, for telling it from every other enemy of the fight.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct EnemyIdentity {
    number: u32,
}

impl EnemyIdentity {
    /// No enemy at all: what is shown while there is no one to fight.
    pub const NOBODY: Self = Self { number: 0 };

    /// The name of the enemy that holds `place` among those of a fight, and is the
    /// `incarnation`th to hold it: the next member of a team that fights in turns comes into
    /// the place of the last, and is another enemy.
    pub const fn new(place: u8, incarnation: u16) -> Self {
        Self {
            number: SOMEONE | (place as u32) << PLACE_SHIFT | incarnation as u32,
        }
    }

    /// Whether it names someone.
    pub const fn is_someone(self) -> bool {
        self.number != Self::NOBODY.number
    }

    /// Whether `shown` is an enemy, and another than this one: what was kept of this one is
    /// then none of `shown`'s. While nobody is shown nothing has become anyone else's.
    pub const fn is_replaced_by(self, shown: Self) -> bool {
        shown.is_someone() && shown.number != self.number
    }

    /// Whether this is someone who came into the place `other` held among the enemies of a
    /// fight: the next member of its team, where a team fights in turns. What was kept of
    /// `other` is then dropped for what is kept of this one.
    pub const fn took_the_place_of(self, other: Self) -> bool {
        self.is_someone()
            && other.is_someone()
            && self.number != other.number
            && self.number >> PLACE_SHIFT == other.number >> PLACE_SHIFT
    }

    /// A number for it, for telling two computer players apart.
    pub fn fold(self, mut fold: impl FnMut(u32)) {
        fold(self.number);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_new_member_in_the_same_place_is_another_enemy() {
        let first = EnemyIdentity::new(1, 0);
        assert_eq!(first, EnemyIdentity::new(1, 0));
        assert_ne!(first, EnemyIdentity::new(1, 1), "the next member of its team");
        assert_ne!(first, EnemyIdentity::new(3, 0), "its partner");
        assert!(first.is_someone());
        assert!(!EnemyIdentity::NOBODY.is_someone());
        assert_eq!(EnemyIdentity::default(), EnemyIdentity::NOBODY);
        assert_ne!(
            EnemyIdentity::new(0, 0),
            EnemyIdentity::NOBODY,
            "the first place is someone's"
        );
    }

    #[test]
    fn the_next_member_takes_the_place_of_the_last_and_a_partner_takes_nobodys() {
        let first = EnemyIdentity::new(1, 0);
        assert!(EnemyIdentity::new(1, 1).took_the_place_of(first));
        assert!(
            !EnemyIdentity::new(3, 0).took_the_place_of(first),
            "its partner stands beside it"
        );
        assert!(!first.took_the_place_of(first));
        assert!(!first.took_the_place_of(EnemyIdentity::NOBODY));
        assert!(!EnemyIdentity::NOBODY.took_the_place_of(first));
    }

    #[test]
    fn only_another_enemy_replaces_one() {
        let first = EnemyIdentity::new(1, 0);
        assert!(first.is_replaced_by(EnemyIdentity::new(3, 0)));
        assert!(first.is_replaced_by(EnemyIdentity::new(1, 1)));
        assert!(!first.is_replaced_by(first));
        assert!(
            !first.is_replaced_by(EnemyIdentity::NOBODY),
            "nobody shown is no one else"
        );
        assert!(
            EnemyIdentity::NOBODY.is_replaced_by(first),
            "what was nobody's is not the first comer's"
        );
    }
}
