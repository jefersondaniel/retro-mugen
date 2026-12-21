//! The buttons that choose a menu item or skip a storyboard.

use mugen_input::{PlayerButton, PlayerInput, TickInput};

/// The buttons that choose a menu item or skip a storyboard: every attack button and Start, one
/// set for every screen (title, select, continue, pose screens, versus, victory, storyboards,
/// options and the demo).
///
/// The six attack buttons follow Ikemen-GO, whose menus choose with a, b, c, x, y and z. Our own
/// rule: Start chooses too, on every screen, as a pad's Start does in other games, and one set
/// serves every screen so a person learns it once.
pub(crate) const CHOOSE_BUTTONS: &[PlayerButton] = &[
    PlayerButton::A,
    PlayerButton::B,
    PlayerButton::C,
    PlayerButton::X,
    PlayerButton::Y,
    PlayerButton::Z,
    PlayerButton::Start,
];

/// The player who pressed a choose button on this tick, if any.
pub(crate) fn choosing_player(input: &TickInput) -> Option<usize> {
    input.players.iter().position(is_choosing)
}

/// Whether this player pressed a choose button on this tick.
pub(crate) fn is_choosing(player: &PlayerInput) -> bool {
    CHOOSE_BUTTONS.iter().any(|&button| player.was_pressed(button))
}

#[cfg(test)]
mod tests {
    use mugen_input::ButtonSet;

    use super::*;

    #[test]
    fn every_attack_button_and_start_choose_and_directions_do_not() {
        for button in PlayerButton::ALL {
            let input = TickInput::default().next([ButtonSet::EMPTY, ButtonSet::EMPTY.with(button)], false);
            let chooses = !matches!(
                button,
                PlayerButton::Up | PlayerButton::Down | PlayerButton::Left | PlayerButton::Right
            );
            assert_eq!(is_choosing(&input.players[1]), chooses, "{button:?}");
            assert_eq!(choosing_player(&input), chooses.then_some(1), "{button:?}");
        }
    }
}
