//! The same expression gives the same result on every platform. This runs on the desktop, and the
//! example `platform_results` prints the same number on a device or in a browser.

mod support;

#[path = "../examples/support/result_vectors.rs"]
mod result_vectors;

use support::simulated_fight;

/// What `platform_results` prints on the desktop, in debug and release builds alike.
const EXPECTED: u32 = 0x1475_60c2;

#[test]
fn every_answer_is_the_one_expected() {
    assert_eq!(
        result_vectors::results_checksum(),
        EXPECTED,
        "an answer changed: if on purpose, set EXPECTED to what platform_results prints"
    );
}
