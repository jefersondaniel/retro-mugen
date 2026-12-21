//! Rumbles the pad of the player a fight asks for.
//!
//! A player's pad is the one the game's own pad mapping gave them ([`InputReader::player_pad`]),
//! if it can rumble. The keyboard has none, so a player without a pad feels nothing.

use engine::prelude::*;
use engine::SampledInputs;
use retro_mugen_game::PadRumble;

use crate::input::InputReader;

/// Plays `pad_rumble` on the pad of the player it names, if it can rumble. One with no strength
/// stops it.
pub fn rumble_pads(input: &SampledInputs, reader: &InputReader, rumble: &mut Rumble, pad_rumble: &PadRumble) {
    let Some(slot) = reader.player_pad(pad_rumble.pad) else {
        return;
    };
    if input.controllers().slot(slot).has_rumble() {
        let effect = RumbleEffect::dual(pad_rumble.strong, pad_rumble.weak, pad_rumble.duration);
        rumble.play(slot, effect);
    }
}
