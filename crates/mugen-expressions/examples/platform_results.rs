//! Prints the checksum of a table of answers, for comparing platforms. It must be what the test
//! `same_results_everywhere` expects, wherever it runs.

#[path = "support/result_vectors.rs"]
mod result_vectors;
#[path = "support/simulated_fight.rs"]
#[allow(dead_code)]
mod simulated_fight;

fn main() {
    println!("{:08x}", result_vectors::results_checksum());
}
