//! Prints the modes a rehearsal found of a character: one `mode` line each, tab-separated under
//! a `#columns` line, and one `mode-move` line for each move seen to come out in one. Numbers
//! and places in the catalog only: nothing here names a character.

use mugen_characters::{ModeEnding, ModeSign, MoveCatalog, MoveMode};

const MODE_COLUMNS: &str = "#columns\tmode\tplace\tsign\tsign-detail\tentered-by\tentering-state\tenter-ticks\t\
power-spent\tpower-drain-per-16\tcontrol\tairborne\theight\trise\tsteer-forward\tsteer-back\tsteer-up\tsteer-down\tsinks\t\
walk\tmoves\tunlocked\tleft-by\tleave-ticks\tdamage-scale\tattack-scale\tdefence-scale\tending\tending-ticks";
const MOVE_COLUMNS: &str = "#columns\tmode-move\tmode\tindex\tstate\trole\tleaves\tunlocked\tstartup\tactive\t\
duration\tfront\ttop\tbottom\tdamage\tknown";

fn sign_of(sign: &ModeSign) -> (&'static str, String) {
    match sign {
        ModeSign::States { .. } => {
            let states: Vec<String> = sign.states().iter().map(i32::to_string).collect();
            ("states", states.join(","))
        }
        ModeSign::Variable { index, plain } => ("variable", format!("var({index})!={plain}")),
        ModeSign::FloatVariable { index, plain_bits } => (
            "float-variable",
            format!("fvar({index})!={}", f32::from_bits(*plain_bits)),
        ),
    }
}

fn or_dash<Value: ToString>(value: Option<Value>) -> String {
    value.map_or_else(|| "-".to_string(), |value| value.to_string())
}

fn mode_line(place: usize, mode: &MoveMode, catalog: &MoveCatalog) {
    let (kind, detail) = sign_of(&mode.sign);
    let (ending, ending_ticks) = match mode.ending {
        ModeEnding::Outlasts { ticks } => ("outlasts", ticks),
        ModeEnding::ByItself { ticks } => ("by-itself", ticks),
    };
    let entering = catalog.moves().get(mode.entered_by as usize);
    let steering = mode.steering;
    println!(
        "mode\t{place}\t{kind}\t{detail}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{ending}\t{ending_ticks}",
        mode.entered_by,
        or_dash(entering.map(|profile| profile.state)),
        mode.enter_ticks,
        mode.power_spent,
        mode.power_drain,
        mode.control,
        mode.airborne,
        mode.height,
        mode.rise,
        steering.forward,
        steering.back,
        steering.up,
        steering.down,
        steering.sinks,
        or_dash(mode.walk_forward),
        mode.moves.len(),
        mode.moves.iter().filter(|kept| kept.unlocked).count(),
        or_dash(mode.left_by),
        mode.leave_ticks,
        or_dash(mode.damage_scale),
        mode.attack_scale,
        mode.defence_scale,
    );
}

/// Prints the modes of `catalog`, which was rehearsed, and what was seen to come out in each.
pub fn print_modes(catalog: &MoveCatalog) {
    let counters = catalog.measurements().counters;
    println!(
        "# modes: {} kept of {} looked into, {} of the moves that hit nothing hinted at by the files",
        catalog.modes().len(),
        counters.mode_candidates,
        catalog.lasting_hints().len()
    );
    println!("{MODE_COLUMNS}");
    for (place, mode) in catalog.modes().iter().enumerate() {
        mode_line(place, mode, catalog);
    }
    println!("{MOVE_COLUMNS}");
    for (place, mode) in catalog.modes().iter().enumerate() {
        for kept in &mode.moves {
            let Some(profile) = catalog.moves().get(kept.move_index as usize) else {
                continue;
            };
            let attack = catalog.attack_of(profile);
            println!(
                "mode-move\t{place}\t{}\t{}\t{:?}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}\t{}",
                kept.move_index,
                profile.state,
                profile.role,
                kept.leaves,
                kept.unlocked,
                or_dash(attack.map(|attack| attack.startup)),
                or_dash(attack.map(|attack| attack.active)),
                or_dash(attack.map(|attack| attack.duration)),
                or_dash(attack.map(|attack| attack.reach.front)),
                or_dash(attack.map(|attack| attack.reach.top)),
                or_dash(attack.map(|attack| attack.reach.bottom)),
                or_dash(attack.map(|attack| attack.damage)),
                or_dash(attack.map(|attack| attack.known.count())),
            );
        }
    }
}
