//! With two enemies, the moves the one not faced is expected to begin each kind with are kept
//! aside, and put back when it is faced again only where working them out again would come to
//! the same: what one of its attacks turned out to be, learnt while the other was faced, is
//! what the computer goes by. On the character of [`test_character`].
//!
//! [`test_character`]: crate::test_character

use super::*;
use crate::planner_tests::sight;
use crate::test_character::{catalog_with_a_shot, Prepared, SHOT_STATE};
use crate::{CommittedMove, MoveKey, HIGHEST_LEVEL};

/// The second enemy of these tests, in the other place.
const PARTNER: EnemyIdentity = EnemyIdentity::new(3, 0);

/// The tests' sight with a second enemy beside the first, the same body under another name,
/// the player facing `faced`.
fn two_enemies_facing(faced: EnemyIdentity) -> Sight {
    let mut shown = sight();
    let mut partner = shown.enemies[0].expect("the tests' sight shows an enemy");
    partner.identity = PARTNER;
    shown.enemies[1] = Some(partner);
    shown.faced = faced;
    shown
}

/// One tick of `player` taken in, facing `faced`, with both enemies playing `theirs`.
fn facing(player: &mut ComputerPlayer, mine: &Prepared, theirs: &Prepared, faced: EnemyIdentity) {
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    player.take_in(
        &two_enemies_facing(faced),
        mine.lent(),
        [theirs.lent(); ENEMIES_SEEN],
        difficulty,
        true,
    );
}

/// The first enemy begins its shot, read as a strike as it begins; the computer turns to the
/// other enemy, and while it faces that one the shot is seen to fire, which makes the attack it
/// came out of a ranged one in place. Faced again, the first enemy is expected to begin each kind
/// with what working its moves out again gives: the shot among the ranged attacks.
#[test]
fn an_enemy_faced_again_is_expected_to_begin_what_its_attacks_turned_out_to_be_meanwhile() {
    let mine = Prepared::of(catalog_with_a_shot());
    let theirs = Prepared::of(catalog_with_a_shot());
    let first = sight().faced;
    let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, 1);
    let difficulty = Difficulty::of_level(HIGHEST_LEVEL);
    for _ in 0..=difficulty.observation_delay {
        facing(&mut player, &mine, &theirs, first);
    }
    let place = player.place_of(first).expect("met");
    let shot = MoveKey::of_body(SHOT_STATE, SHOT_STATE);
    player.enemies[place].committed.note(CommittedMove {
        identity: shot,
        kind: Commitment::Strike,
        in_the_air: false,
        power: 0,
    });
    facing(&mut player, &mine, &theirs, first);
    let as_a_strike = player.expected;
    assert_eq!(as_a_strike.enemy(), Some(first));
    facing(&mut player, &mine, &theirs, PARTNER);
    assert_eq!(player.expected.enemy(), Some(PARTNER));
    // The shot fires while the partner is faced.
    let recorded = player.enemies[place].committed.recorded();
    let newest = player.enemies[place].committed.newest_if(recorded).expect("the shot");
    newest.kind = Commitment::Ranged;
    // A player that had nothing aside works the first enemy's moves out again.
    let mut worked_out_again = player;
    worked_out_again.expected_aside = ExpectedMoves::default();
    facing(&mut worked_out_again, &mine, &theirs, first);
    assert_ne!(
        worked_out_again.expected, as_a_strike,
        "the shot is expected as ranged now"
    );
    facing(&mut player, &mine, &theirs, first);
    assert_eq!(player.expected, worked_out_again.expected);
}
