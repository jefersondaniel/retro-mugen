//! What differs first between two fights that should be the same, in words: for telling why a
//! copy of a fight that was played on didn't come to what the fight came to.

use mugen_ai::ComputerSeats;
use mugen_fight::{FightState, Player};

/// The first thing `first` and `second` differ in, in the order a save names a fight's parts,
/// each with its computer players, `first_computers` and `second_computers`. For players it says
/// which, and what of it.
pub fn first_difference(
    first: &FightState,
    first_computers: &ComputerSeats,
    second: &FightState,
    second_computers: &ComputerSeats,
) -> String {
    let before_players = [
        ("the tick", first.tick != second.tick),
        ("the buttons held", first.input != second.input),
        ("the fight's random numbers", first.random != second.random),
        ("a computer player", first_computers != second_computers),
        ("the background", first.background != second.background),
        ("the camera", first.camera != second.camera),
    ];
    let after_players = [
        ("the fight's assertions", first.assertions != second.assertions),
        ("the fight screen", first.fight_screen != second.fight_screen),
        ("the pauses", first.pauses != second.pauses),
        ("the sounds of the tick", first.sounds != second.sounds),
        ("the sounds stopped", first.sound_stops != second.sound_stops),
        ("the sounds panned", first.sound_pans != second.sound_pans),
        ("the rumbles", first.rumbles != second.rumbles),
        ("the game animations", first.game_animations != second.game_animations),
        ("the explods", first.explods != second.explods),
        ("the after-images", first.after_images != second.after_images),
        ("the colours", first.colors != second.colors),
        ("the combo hits", first.combo_hits != second.combo_hits),
        ("the screen shake", first.shake != second.shake),
        ("the round", first.round != second.round),
        ("the score", first.score != second.score),
        ("the announcements", first.announcements != second.announcements),
        ("the next player's ID", first.next_player_id != second.next_player_id),
        ("the stage scene", first.stage_scene != second.stage_scene),
        ("what the teams keep", first.team_variables != second.team_variables),
        ("the clipboards", first.clipboards != second.clipboards),
    ];
    let named = |parts: &[(&str, bool)]| {
        parts
            .iter()
            .find(|(_, differs)| *differs)
            .map(|(name, _)| name.to_string())
    };
    named(&before_players)
        .or_else(|| (first.players != second.players).then(|| player_difference(first, second)))
        .or_else(|| named(&after_players))
        .unwrap_or_else(|| "something no part above holds".to_string())
}

/// Which player differs first, and in what.
fn player_difference(first: &FightState, second: &FightState) -> String {
    let roots = first.players.root_count();
    let slots = first.players.reached().iter().zip(second.players.reached());
    for (slot, (one, other)) in slots.enumerate() {
        let who = if slot < roots { "a root player" } else { "a helper" };
        if one.in_use != other.in_use {
            return format!("{who} that is there in one and not in the other");
        }
        if one.in_use && one != other {
            return format!("{who}: {}", part_of_player(one, other));
        }
    }
    "how many helpers there are".to_string()
}

fn part_of_player(one: &Player, other: &Player) -> String {
    if let Some(cell) = one.cells.iter().zip(&other.cells).position(|(one, other)| one != other) {
        return format!("cell {cell}");
    }
    let parts = [
        ("its position", one.position != other.position),
        ("its velocity", one.velocity != other.velocity),
        ("its float variables", one.float_variables != other.float_variables),
        ("its animation", one.animation != other.animation),
        ("its commands", one.commands != other.commands),
        ("its attack", one.attack != other.attack),
        ("what hit it", one.get_hit != other.get_hit),
        ("its projectiles", one.projectiles != other.projectiles),
        ("who it fights", one.opponent != other.opponent),
    ];
    parts
        .iter()
        .find(|(_, differs)| *differs)
        .map_or("something else of it", |(name, _)| name)
        .to_string()
}
