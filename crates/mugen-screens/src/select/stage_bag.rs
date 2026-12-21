//! [`StageBag`]: the random stages still to come, so that every offered stage comes up before
//! any comes up again.

use mugen_random::Random;

use crate::StageReference;

/// The offered stages a random choice hasn't drawn yet, shuffled, and the last one drawn. An
/// empty bag fills again with every offered stage, shuffled, and a refilled bag never starts
/// with the stage drawn last. Follows Ikemen-GO.
///
/// Whoever draws random stages keeps a bag from one draw to the next: the select screen keeps
/// one for the session ([`crate::SelectMemory`]), a run of arcade mode one for the run.
#[derive(Clone, PartialEq, Eq, Debug, Default)]
pub struct StageBag {
    /// The stages still to come, the next at the end.
    left: Vec<StageReference>,
    /// How many stages the bag was filled for.
    filled_for: usize,
    last_drawn: Option<StageReference>,
}

impl StageBag {
    /// The next stage among `count`, from 0; [`crate::SelectData::random_stage`] asks only when
    /// there is one or more. Our own rule: a bag filled for another number of stages starts
    /// again, as Ikemen-GO empties its bag when the stage list changes.
    pub(crate) fn draw(&mut self, count: usize, random: &mut Random) -> StageReference {
        if self.filled_for != count {
            self.left.clear();
        }
        if self.left.is_empty() {
            self.refill(count, random);
        }
        let drawn = self.left.pop().unwrap_or(StageReference(0));
        self.last_drawn = Some(drawn);
        drawn
    }

    /// Fills the bag with the `count` stages, shuffled. When the next would be the one drawn last,
    /// it goes to the far end of the bag instead, which moves every other stage one place on.
    fn refill(&mut self, count: usize, random: &mut Random) {
        self.left.extend((0..count).map(StageReference));
        self.filled_for = count;
        for last in (1..count).rev() {
            let other = random.new_int(0, last as i32) as usize;
            self.left.swap(last, other);
        }
        if count > 1 && self.left.last().copied() == self.last_drawn {
            self.left.rotate_right(1);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const SEED: i32 = 7;
    const STAGES: usize = 5;

    #[test]
    fn every_stage_comes_once_before_any_comes_again() {
        let mut bag = StageBag::default();
        let mut random = Random::new(SEED);
        for _ in 0..4 {
            let mut drawn: Vec<usize> = (0..STAGES).map(|_| bag.draw(STAGES, &mut random).0).collect();
            drawn.sort_unstable();
            assert_eq!(drawn, (0..STAGES).collect::<Vec<_>>());
        }
    }

    #[test]
    fn a_refilled_bag_never_starts_with_the_stage_drawn_last() {
        for seed in 1..200 {
            let mut bag = StageBag::default();
            let mut random = Random::new(seed);
            let mut last = None;
            for draw in 0..4 * STAGES {
                let stage = bag.draw(STAGES, &mut random);
                if draw % STAGES == 0 && last.is_some() {
                    assert_ne!(Some(stage), last, "seed {seed}, draw {draw}");
                }
                last = Some(stage);
            }
        }
    }

    #[test]
    fn one_stage_always_comes_and_a_changed_count_starts_again() {
        let mut bag = StageBag::default();
        let mut random = Random::new(SEED);
        assert_eq!(bag.draw(1, &mut random), StageReference(0));
        assert_eq!(bag.draw(1, &mut random), StageReference(0));
        bag.draw(STAGES, &mut random);
        let fewer = 2;
        for _ in 0..2 * fewer {
            assert!(
                bag.draw(fewer, &mut random).0 < fewer,
                "only stages of the shorter list"
            );
        }
    }
}
