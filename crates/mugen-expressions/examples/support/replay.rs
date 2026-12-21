//! Replays made-up ticks over a character's code, and says what they cost.

use mugen_expressions::{Machine, PlayerIndex};

use crate::simulated_fight::SimulatedFight;
use crate::state_code::CompiledCode;

const TICKS: usize = 600;
const ROUNDS: usize = 3;
/// About what a frame's other work leaves in the caches of these CPUs: enough to push
/// everything else out of their 512 KB second level.
const CACHE_POLLUTION_BYTES: usize = 1 << 20;
const CACHE_LINE_WORDS: usize = 16;
const OPPONENT_AI_LEVEL: i32 = 8;
const FIGHTERS: [PlayerIndex; 2] = [0, 1];

pub struct Outcome {
    pub mean_microseconds: f64,
    pub median_microseconds: f64,
    pub worst_percent_microseconds: f64,
    pub checksum: u32,
}

/// Runs the code of `compiled` for a while. Each tick, each fighter walks states -3, -2, -1 and
/// the one it is in, and no controller does anything, as they don't exist yet.
pub fn replay(
    compiled: &CompiledCode,
    machine: &mut Machine,
    pollution: Option<&mut [u32]>,
    samples: &mut Vec<f64>,
    now_nanoseconds: &dyn Fn() -> f64,
) -> Outcome {
    let mut fight = SimulatedFight::new(compiled.command_count, compiled.state_cycle(), OPPONENT_AI_LEVEL);
    let special: Vec<usize> = [-3, -2, -1]
        .iter()
        .filter_map(|number| compiled.state_index(*number))
        .collect();
    let mut checksum = 0u32;
    let mut pollution = pollution;
    samples.clear();
    for _ in 0..TICKS {
        fight.begin_tick();
        if let Some(words) = pollution.as_deref_mut() {
            for at in (0..words.len()).step_by(CACHE_LINE_WORDS) {
                words[at] = words[at].wrapping_add(1);
            }
        }
        let start = now_nanoseconds();
        for player in FIGHTERS {
            for state in &special {
                checksum = walk(compiled, *state, machine, player, &mut fight, checksum);
            }
            let current = fight.players[player].current_state;
            checksum = walk(compiled, current, machine, player, &mut fight, checksum);
        }
        samples.push(now_nanoseconds() - start);
    }
    let mean = samples.iter().sum::<f64>() / samples.len() as f64;
    samples.sort_by(|left, right| left.total_cmp(right));
    Outcome {
        mean_microseconds: mean / 1e3,
        median_microseconds: samples[samples.len() / 2] / 1e3,
        worst_percent_microseconds: samples[samples.len() * 99 / 100] / 1e3,
        checksum: fight.mix_results_into(checksum),
    }
}

#[inline]
fn walk(
    compiled: &CompiledCode,
    state: usize,
    machine: &mut Machine,
    player: PlayerIndex,
    fight: &mut SimulatedFight,
    mut checksum: u32,
) -> u32 {
    let mut cursor = compiled.states[state].1.start();
    while let Some(controller) = machine.next_firing(&compiled.program, &mut cursor, player, fight) {
        checksum = checksum.rotate_left(5) ^ controller;
    }
    checksum
}

/// Measures a character's code with and without what a frame does to the caches, and reports it.
pub fn benchmark(compiled: &CompiledCode, now_nanoseconds: &dyn Fn() -> f64, emit: &mut dyn FnMut(&str)) {
    emit(&format!(
        "{} lines, {} expressions not understood, {} KB compiled",
        compiled.line_count,
        compiled.failures,
        compiled.program.size_in_bytes() / 1024
    ));
    let mut machine = Machine::new();
    let mut pollution = vec![1u32; CACHE_POLLUTION_BYTES / size_of::<u32>()];
    let mut samples = Vec::with_capacity(TICKS);
    replay(compiled, &mut machine, None, &mut samples, now_nanoseconds);
    let mut warm: Option<Outcome> = None;
    let mut cold: Option<Outcome> = None;
    for _ in 0..ROUNDS {
        let outcome = replay(compiled, &mut machine, None, &mut samples, now_nanoseconds);
        if warm
            .as_ref()
            .is_none_or(|best| outcome.mean_microseconds < best.mean_microseconds)
        {
            warm = Some(outcome);
        }
        let outcome = replay(
            compiled,
            &mut machine,
            Some(&mut pollution),
            &mut samples,
            now_nanoseconds,
        );
        if cold
            .as_ref()
            .is_none_or(|best| outcome.mean_microseconds < best.mean_microseconds)
        {
            cold = Some(outcome);
        }
    }
    let (warm, cold) = (warm.unwrap(), cold.unwrap());
    emit(&format!(
        "microseconds per tick: warm caches mean {:.1} median {:.1} p99 {:.1}; other work between ticks mean {:.1} median {:.1} p99 {:.1}; checksum {:08x}",
        warm.mean_microseconds,
        warm.median_microseconds,
        warm.worst_percent_microseconds,
        cold.mean_microseconds,
        cold.median_microseconds,
        cold.worst_percent_microseconds,
        warm.checksum,
    ));
    if warm.checksum != cold.checksum {
        emit("the checksums with and without other work differ: this is a bug");
    }
}
