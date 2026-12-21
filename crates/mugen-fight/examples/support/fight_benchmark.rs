//! Times a scripted fight, with caches left warm and with them made cold between ticks, and
//! what saving it costs.

use mugen_fight::{ButtonSource, FightData, FightState, NoOtherButtons, Player};
use mugen_input::ButtonSet;

use crate::scripted_fight::{new_fight, simul_data, FightScript, ScriptedPartners, TICKS};

/// What a frame's other work leaves in the caches of low-end CPUs: enough to push everything
/// else out of their 512 KB second level.
pub const CACHE_POLLUTION_BYTES: usize = 1 << 20;
const CACHE_LINE_WORDS: usize = 16;
const WORST_PERCENT: usize = 99;
const NEAR_WORST_PERCENT: usize = 95;
const PERCENT: usize = 100;

/// What ticks cost, in microseconds.
pub struct TickCosts {
    pub mean: f64,
    pub median: f64,
    /// The 95th percentile, which `mugen-ai`'s `computer_benchmark` prints of a computer player.
    #[allow(dead_code)]
    pub near_worst: f64,
    pub worst_percent: f64,
    pub worst: f64,
}

/// Pushes what was in the caches out of them, when there is `pollution` to do it with.
pub fn pollute(pollution: Option<&mut [u32]>) {
    if let Some(words) = pollution {
        for at in (0..words.len()).step_by(CACHE_LINE_WORDS) {
            words[at] = words[at].wrapping_add(1);
        }
    }
}

pub fn costs_of(samples: &mut [f64]) -> TickCosts {
    samples.sort_by(|left, right| left.total_cmp(right));
    TickCosts {
        mean: samples.iter().sum::<f64>() / samples.len() as f64,
        median: samples[samples.len() / 2],
        near_worst: samples[samples.len() * NEAR_WORST_PERCENT / PERCENT],
        worst_percent: samples[samples.len() * WORST_PERCENT / PERCENT],
        worst: samples[samples.len() - 1],
    }
}

/// One run through the fight, timing each tick: the script presses for its people, and
/// `others` for the root players no person plays. `now` answers nanoseconds, which a browser has
/// its own way of giving.
pub fn timed_fight(
    data: FightData,
    mut held: impl FnMut() -> [ButtonSet; 2],
    others: &mut impl ButtonSource,
    now: &dyn Fn() -> f64,
    mut pollution: Option<&mut [u32]>,
) -> TickCosts {
    let mut state = new_fight(data);
    let mut samples = Vec::with_capacity(TICKS);
    for _ in 0..TICKS {
        let held = held();
        pollute(pollution.as_deref_mut());
        let start = now();
        state.tick_with(&data, held, others);
        samples.push((now() - start) / 1000.0);
    }
    costs_of(&mut samples)
}

/// One run through the scripted fight, timing each tick.
fn timed_scripted_fight(data: FightData, now: &dyn Fn() -> f64, pollution: Option<&mut [u32]>) -> TickCosts {
    let mut script = FightScript::new();
    timed_fight(data, || script.next(), &mut ScriptedPartners::new(), now, pollution)
}

/// What saves of a fight cost, and about how much each copies.
struct SaveCosts {
    costs: TickCosts,
    /// The bytes a save copies that can be counted from outside the fight: the median over
    /// the ticks, and the most.
    median_bytes: usize,
    most_bytes: usize,
}

/// About how many bytes saving `state` copies: the fight's own value, each slot in use with
/// its cells and projectiles, what is shown by itself and what the teams keep. Backgrounds, after-images, clipboards and the players' command histories aren't
/// counted: nothing outside the fight can tell how much room they hold.
fn saved_bytes(state: &FightState) -> usize {
    fn bytes_of<Item>(items: &[Item]) -> usize {
        std::mem::size_of_val(items)
    }
    let players: usize = state
        .players
        .reached()
        .iter()
        .filter(|player| player.in_use)
        .map(|player| std::mem::size_of::<Player>() + bytes_of(&player.cells) + bytes_of(&player.projectiles))
        .sum();
    std::mem::size_of::<FightState>()
        + players
        + bytes_of(&state.explods)
        + bytes_of(&state.game_animations)
        + bytes_of(&state.sounds)
        + std::mem::size_of_val(&*state.team_variables)
}

/// One run through the scripted fight, timing a save of it on each tick: a copy over an older
/// save, which is what a rollback keeps and what anything that plays a copy of the fight on
/// starts from.
fn timed_saves(data: FightData, now: &dyn Fn() -> f64, mut pollution: Option<&mut [u32]>) -> SaveCosts {
    let mut state = new_fight(data);
    let mut script = FightScript::new();
    let mut saved = state.clone();
    let mut samples = Vec::with_capacity(TICKS);
    let mut bytes = Vec::with_capacity(TICKS);
    for _ in 0..TICKS {
        pollute(pollution.as_deref_mut());
        let start = now();
        saved.clone_from(&state);
        std::hint::black_box(&saved);
        samples.push((now() - start) / 1000.0);
        bytes.push(saved_bytes(&state));
        state.tick_with(&data, script.next(), &mut NoOtherButtons);
    }
    bytes.sort_unstable();
    SaveCosts {
        costs: costs_of(&mut samples),
        median_bytes: bytes[bytes.len() / 2],
        most_bytes: bytes[bytes.len() - 1],
    }
}

/// What a line of costs says.
pub fn describe(what: &str, costs: &TickCosts) -> String {
    format!(
        "{what}: mean {:.1} median {:.1} p99 {:.1} worst {:.1} us per tick",
        costs.mean, costs.median, costs.worst_percent, costs.worst
    )
}

/// Prints what a fight costs, warm and then cold.
pub fn benchmark(data: FightData, now: &dyn Fn() -> f64, print: &mut dyn FnMut(String)) {
    // The first run is what a device's code and data take to settle.
    timed_scripted_fight(data, now, None);
    print(describe("warm", &timed_scripted_fight(data, now, None)));
    let mut pollution = vec![0u32; CACHE_POLLUTION_BYTES / std::mem::size_of::<u32>()];
    print(describe("cold", &timed_scripted_fight(data, now, Some(&mut pollution))));
    for (caches, save) in [
        ("warm", timed_saves(data, now, None)),
        ("cold", timed_saves(data, now, Some(&mut pollution))),
    ] {
        print(format!(
            "a save of the fight, {caches}: mean {:.1} median {:.1} p99 {:.1} worst {:.1} us per save; it copies about {} bytes, {} at most",
            save.costs.mean, save.costs.median, save.costs.worst_percent, save.costs.worst, save.median_bytes, save.most_bytes
        ));
    }
    // Four characters at once: the script's people lead each side, and scripts of their own
    // play the partners.
    print(describe(
        "two against two cold",
        &timed_scripted_fight(simul_data(data), now, Some(&mut pollution)),
    ));
}
