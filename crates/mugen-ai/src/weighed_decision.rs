//! [`WeighedDecision`]: a decision of a computer player laid open, for whoever measures how well
//! the planner judges.
//!
//! This is a way in for measurement and nothing else. A harness reads what a decision weighed
//! with [`ComputerPlayer::decision_ahead`](crate::ComputerPlayer::decision_ahead), makes a copy
//! of the fight carry out each candidate in turn with
//! [`ComputerPlayer::start_instead`](crate::ComputerPlayer::start_instead), and holds what each
//! was expected to be worth against what it came to. No game calls either: a computer player
//! nobody measures plays exactly as it does without them.

use crate::{BodySight, Distribution, MoveReading, Plan, Situation, TacticalContext, Threat};

/// How many candidates of a decision are shown: the best of them.
pub const MOST_WEIGHED_SHOWN: usize = 8;

/// One candidate of a decision, as the planner weighed it.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct WeighedCandidate {
    /// What it would do. Its `expected` is what it was expected to be worth, before any
    /// correction learned for its kind: what its outcome is held against.
    pub plan: Plan,
    /// Its kind of action, as [`Action::kind`](crate::Action::kind) numbers them.
    pub kind: u8,
    /// What it was ranked by: its expectation with what was learned added.
    pub score: i32,
}

/// What a computer player weighs at a decision it makes while free to act, and what it goes
/// on to do.
#[derive(Clone, Copy, PartialEq, Eq, Debug, Default)]
pub struct WeighedDecision {
    /// The best candidates, best first. Only the first `count` are candidates.
    pub candidates: [WeighedCandidate; MOST_WEIGHED_SHOWN],
    pub count: u8,
    /// How many candidates were weighed in all.
    pub weighed: u8,
    /// What it starts: its pick, or what its hands do instead when they slip.
    pub picked: WeighedCandidate,
    /// The place of that among every candidate weighed, best first, which may be past those
    /// shown.
    pub picked_place: u8,
    /// The situation it decides in, and what it makes of what it saw of its opponent.
    pub context: TacticalContext,
    pub threat: Threat,
    /// How likely it took each commitment to be the opponent's next, in 4096ths, and when it
    /// took the opponent to be free.
    pub their_shares: Distribution,
    pub their_free_in: i32,
    /// It decides while its player can do nothing
    /// ([`OwnSight::is_helpless`](crate::OwnSight::is_helpless)).
    pub helpless: bool,
}

impl WeighedDecision {
    /// The candidates shown, best first.
    pub fn shown(&self) -> &[WeighedCandidate] {
        &self.candidates[..self.count as usize]
    }
}

/// What a computer player makes, on a tick, of the enemy it faces, before it decides anything:
/// for whoever holds its reading of the present against the fight's. Read with
/// [`ComputerPlayer::reading_ahead`](crate::ComputerPlayer::reading_ahead).
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub struct ReadingAhead {
    /// What it makes of the tick with that enemy, as every price reads it.
    pub situation: Situation,
    /// That enemy's body as its late sight shows it.
    pub their_body: BodySight,
    /// The move its late sight shows that enemy in, as it was read: `None` for a body seen in
    /// no attack of its own, or in one nothing is known of.
    pub their_move: Option<MoveReading>,
    /// How many ticks before now the one start of each kind it may have begun unseen may lie,
    /// and whether none was placed there because its seen motion is carried past them.
    pub unseen_ticks: i32,
    pub unseen_ruled_out_by_motion: bool,
}

#[cfg(test)]
mod tests {
    use mugen_characters::MoveCatalog;

    use crate::test_character::Prepared;
    use crate::{
        BodySight, ComputerPlayer, EnemyBody, EnemyIdentity, EnemySight, OwnSight, Policy, Sight, Spot, HIGHEST_LEVEL,
    };

    /// The enemy the sights of these tests show.
    const THEM: EnemyIdentity = EnemyIdentity::new(1, 0);

    const SEED: i32 = 7;
    const TICKS: usize = 240;
    const LIFE: i32 = 1000;
    const SCREEN_EDGE: i32 = 300;
    const APART: i32 = 60;

    /// Two players standing free, a little apart, in the middle of the screen.
    fn sight() -> Sight {
        let standing_at = |x: i32| BodySight {
            spot: Spot { x, y: 0 },
            in_own_states: true,
            ..BodySight::default()
        };
        Sight {
            me: OwnSight {
                body: standing_at(-APART),
                control: true,
                life_maximum: LIFE,
                ..OwnSight::default()
            },
            enemies: [
                Some(EnemySight {
                    identity: THEM,
                    shown: EnemyBody {
                        body: standing_at(APART),
                        ..EnemyBody::default()
                    },
                    life_maximum: LIFE,
                    ..EnemySight::default()
                }),
                None,
            ],
            faced: THEM,
            left_edge: -SCREEN_EDGE,
            right_edge: SCREEN_EDGE,
            ..Sight::default()
        }
    }

    #[test]
    fn a_decision_read_ahead_is_the_one_made_and_any_of_its_candidates_can_be_started_instead() {
        let catalog = Prepared::of(MoveCatalog::empty());
        let sight = sight();
        let mut player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, SEED);
        let mut decisions = 0;
        for _ in 0..TICKS {
            let ahead = player.decision_ahead(&sight, catalog.lent(), [catalog.lent(); 2], true);
            if let Some(ahead) = &ahead {
                decisions += 1;
                assert!(ahead.shown().windows(2).all(|pair| pair[0].score >= pair[1].score));
                for (place, candidate) in ahead.shown().iter().enumerate() {
                    let mut copy = player;
                    copy.start_instead(place as u8);
                    copy.step(&sight, catalog.lent(), [catalog.lent(); 2], true);
                    assert_eq!(copy.plan(), candidate.plan, "the candidate at place {place}");
                }
            }
            player.step(&sight, catalog.lent(), [catalog.lent(); 2], true);
            if let Some(ahead) = ahead {
                assert_eq!(player.plan(), ahead.picked.plan);
            }
        }
        assert!(decisions > 10, "{decisions} decisions");
    }

    #[test]
    fn a_player_that_is_not_acting_decides_nothing() {
        let catalog = Prepared::of(MoveCatalog::empty());
        let player = ComputerPlayer::new(HIGHEST_LEVEL, Policy::Adaptive, SEED);
        assert_eq!(
            player.decision_ahead(&sight(), catalog.lent(), [catalog.lent(); 2], false),
            None
        );
    }
}
