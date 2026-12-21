//! The two sets every run of the loops and of the stand-ins is played on, fixed for ever: the
//! seeds and loops anything may be tuned on, and those held out to test on, which nothing may
//! be tuned on. Of the 24 seeds the runs used before the split, the first twelve places are
//! the training seeds: every quick screen of eight seeds played them, so they are the ones
//! already tuned on. The other twelve are held out. Which loops are held out is
//! [`crate::simple_loops::held_out`]'s.

use crate::simple_loops::LoopSet;

/// The places of the seeds of each set, among those `seed_at` counts.
pub const TRAINING_SEED_PLACES: [i32; 12] = [0, 1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11];
pub const HELD_OUT_SEED_PLACES: [i32; 12] = [12, 13, 14, 15, 16, 17, 18, 19, 20, 21, 22, 23];

/// The set a run is played on.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
pub enum Set {
    Train,
    HeldOut,
    /// Both, every seed and loop.
    All,
}

impl Set {
    pub fn named(name: &str) -> Option<Self> {
        match name {
            "train" => Some(Set::Train),
            "held-out" => Some(Set::HeldOut),
            "all" => Some(Set::All),
            _ => None,
        }
    }

    pub fn name(self) -> &'static str {
        match self {
            Set::Train => "train",
            Set::HeldOut => "held-out",
            Set::All => "all",
        }
    }

    /// The places of its seeds; of both sets, one of each in turn, so that the first few are
    /// of both.
    pub fn seed_places(self) -> Vec<i32> {
        match self {
            Set::Train => TRAINING_SEED_PLACES.to_vec(),
            Set::HeldOut => HELD_OUT_SEED_PLACES.to_vec(),
            Set::All => TRAINING_SEED_PLACES
                .iter()
                .zip(HELD_OUT_SEED_PLACES)
                .flat_map(|(trained, held)| [*trained, held])
                .collect(),
        }
    }

    /// Whether a loop of `set` is played in it.
    pub fn plays(self, set: LoopSet) -> bool {
        match self {
            Set::Train => set == LoopSet::Train,
            Set::HeldOut => set == LoopSet::HeldOut,
            Set::All => true,
        }
    }
}

/// The lines that say a run's split, for the top of its output: the set, its seeds by place
/// and by value, and, when loops are played, the held-out loops.
pub fn split_lines(set: Set, seeds: &[i32], held_out_loops: &[&str]) -> Vec<String> {
    let places = |places: &[i32]| {
        places
            .iter()
            .map(|place| place.to_string())
            .collect::<Vec<_>>()
            .join(",")
    };
    let mut lines = vec![
        format!(
            "split: set {}; training seeds at places {}; held-out seeds at places {}; nothing is tuned on the held-out set",
            set.name(),
            places(&TRAINING_SEED_PLACES),
            places(&HELD_OUT_SEED_PLACES)
        ),
        format!(
            "split: seeds played {}",
            seeds.iter().map(|seed| seed.to_string()).collect::<Vec<_>>().join(",")
        ),
    ];
    if !held_out_loops.is_empty() {
        lines.push(format!("split: held-out loops {}", held_out_loops.join(",")));
    }
    lines
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The split never changes: twelve and twelve of the first 24 places, apart, and the
    /// training set the first twelve.
    #[test]
    fn the_split_of_seeds_is_fixed() {
        let mut every: Vec<i32> = Set::All.seed_places();
        assert_eq!(every.len(), 24);
        every.sort();
        assert_eq!(every, (0..24).collect::<Vec<_>>());
        assert_eq!(Set::Train.seed_places(), (0..12).collect::<Vec<_>>());
        assert_eq!(Set::HeldOut.seed_places(), (12..24).collect::<Vec<_>>());
        assert!(!TRAINING_SEED_PLACES
            .iter()
            .any(|place| HELD_OUT_SEED_PLACES.contains(place)));
        assert_eq!(&Set::All.seed_places()[..4], &[0, 12, 1, 13]);
    }
}
