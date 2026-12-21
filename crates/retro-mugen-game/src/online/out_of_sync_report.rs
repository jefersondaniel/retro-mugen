//! [`out_of_sync_report`]: a short text a person can send to whoever looks into a match that went
//! out of sync.

use std::fmt::Write;

use netplay_protocol::MatchKey;

use super::OnlineFight;

/// How many of the last confirmed ticks' buttons the report lists.
const REPORTED_TICKS: u32 = 8;

/// The versions, the match key, the tick, both digests when this peer found the difference (only
/// this peer's when it was told), and the buttons of the last confirmed ticks.
pub fn out_of_sync_report(
    key: &MatchKey,
    fight: Option<&OnlineFight>,
    tick: u32,
    ours: Option<u64>,
    theirs: Option<u64>,
) -> String {
    let mut text = String::new();
    let unknown = "unknown".to_string();
    let hex = |digest: Option<u64>| digest.map_or(unknown.clone(), |digest| format!("{digest:016x}"));
    let _ = writeln!(text, "retro-mugen online match out of sync");
    let _ = writeln!(text, "engine version: {}", key.engine_version);
    let _ = writeln!(text, "match key: {}", key.to_query());
    let _ = writeln!(text, "tick: {tick}");
    let _ = writeln!(text, "this game's digest: {}", hex(ours));
    let _ = writeln!(text, "the other game's digest: {}", hex(theirs));
    if let Some(fight) = fight {
        let _ = writeln!(text, "local seat: {}", fight.local_seat());
        let last = fight.confirmed_tick().map_or(0, |tick| tick + 1);
        let first = last.saturating_sub(REPORTED_TICKS).max(fight.oldest_confirmed_input());
        let _ = writeln!(text, "last confirmed buttons, by seat:");
        for input in fight.confirmed_inputs(first..last) {
            let bits: Vec<String> = input
                .buttons
                .iter()
                .map(|buttons| format!("{:04x}", buttons.bits()))
                .collect();
            let _ = writeln!(text, "  tick {}: {}", input.tick, bits.join(" "));
        }
    }
    text
}
