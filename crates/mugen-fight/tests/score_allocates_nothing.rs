//! Saving a match's score for a rollback allocates nothing, however many wins it records.

#[path = "support/counting_allocator.rs"]
mod counting_allocator;

use counting_allocator::allocations;
use mugen_fight::{MatchScore, Teams, WinIcon, WonRound, SIDE_COUNT};

#[test]
fn saving_a_score_over_an_older_copy_allocates_nothing_as_wins_are_recorded() {
    const WINS_NEEDED: i32 = 12;
    let mut score = MatchScore::new(&Teams::versus(), [WINS_NEEDED; SIDE_COUNT]);
    let mut saved = score.clone();
    let before = allocations();
    for side in 0..SIDE_COUNT {
        for win in 0..WINS_NEEDED as usize {
            score.won_rounds[side].push(WonRound {
                icon: WinIcon::ALL[win % WinIcon::ALL.len()],
                perfect: win % 2 == 0,
            });
            saved.clone_from(&score);
        }
    }
    assert_eq!(allocations(), before);
    assert_eq!(saved, score);
}
