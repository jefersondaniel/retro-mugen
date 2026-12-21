//! Reads a pad the way the game maps it: its buttons by position, and its left stick as
//! directions.
//!
//! A pad is read three ways, as consoles and Godot's default `ui_accept` and `ui_cancel` have
//! it:
//!
//! - **In a fight**, every input drives the button bound to it, but Start, which pauses.
//! - **In menus**, South confirms, as A, and East goes back; the other buttons do nothing, but
//!   for the directions bound to them.
//! - **Picking a character** on the select screen, every input but East and Start drives its
//!   button, so each button picks its palette, as on a keyboard; East goes back.

use engine::host::controller::LEFT_STICK_DEADZONE;
use engine::{ControllerAxis, ControllerButton, ControllerSnapshot};
use mugen_input::{ButtonBindings, ButtonSet, PadInput, PlayerButton};

use super::counts_as_held;

/// The left stick's directions, with the player button each one moves, in [`PadInput::ALL`]'s
/// order.
const STICK_DIRECTIONS: [(PadInput, PlayerButton); 4] = [
    (PadInput::LeftStickLeft, PlayerButton::Left),
    (PadInput::LeftStickRight, PlayerButton::Right),
    (PadInput::LeftStickUp, PlayerButton::Up),
    (PadInput::LeftStickDown, PlayerButton::Down),
];

/// The pad's Start, which pauses a fight.
const PAUSE: PadInput = PadInput::Start;
/// The pad's Select, which minimizes training's menu.
const MINIMIZE: PadInput = PadInput::Select;
/// The pad's South, which confirms in menus.
const MENU_ACCEPT: PadInput = PadInput::South;
/// The button South holds in menus, whatever it is bound to: one every menu confirms with, as
/// it does with any of M.U.G.E.N's buttons.
const MENU_ACCEPT_BUTTON: PlayerButton = PlayerButton::A;
/// The pad's East, which goes back in menus and when picking a character.
const MENU_BACK: PadInput = PadInput::East;
/// The inputs whose bindings a fight doesn't read.
const KEPT_IN_FIGHTS: [PadInput; 1] = [PAUSE];
/// The inputs whose bindings picking a character doesn't read.
const KEPT_WHEN_PICKING: [PadInput; 2] = [PAUSE, MENU_BACK];
/// The inputs whose bindings menus don't read.
const KEPT_IN_MENUS: [PadInput; 3] = [PAUSE, MENU_BACK, MENU_ACCEPT];
/// The buttons menus read from a pad's bindings: the directions.
const MENU_DIRECTIONS: ButtonSet = ButtonSet::EMPTY
    .with(PlayerButton::Up)
    .with(PlayerButton::Down)
    .with(PlayerButton::Left)
    .with(PlayerButton::Right);

/// One connected pad on one frame.
pub(super) struct Pad<'a> {
    controller: &'a ControllerSnapshot,
    /// The directions the left stick points in, as player buttons.
    stick: ButtonSet,
}

impl<'a> Pad<'a> {
    pub(super) fn new(controller: &'a ControllerSnapshot) -> Self {
        Self {
            controller,
            stick: stick_directions(controller),
        }
    }

    /// The directions the left stick points in, as player buttons.
    pub(super) fn stick(&self) -> ButtonSet {
        self.stick
    }

    /// The buttons a player holds on this pad in a fight with `bindings`: every bound input but
    /// Start, which pauses. The left stick always moves too, whatever the directions are bound
    /// to.
    pub(super) fn held_in_fights(&self, bindings: &ButtonBindings<PadInput>) -> ButtonSet {
        self.held_except(bindings, &KEPT_IN_FIGHTS)
    }

    /// The buttons a player picks a character with on this pad with `bindings`: every bound
    /// input but Start and East, which goes back. The left stick moves, as in a fight.
    pub(super) fn held_when_picking(&self, bindings: &ButtonBindings<PadInput>) -> ButtonSet {
        self.held_except(bindings, &KEPT_WHEN_PICKING)
    }

    /// The buttons a player holds on this pad in menus with `bindings`: the directions bound to
    /// any input but South, East and Start, and A from South, which confirms. The left stick
    /// moves, as in a fight.
    pub(super) fn held_in_menus(&self, bindings: &ButtonBindings<PadInput>) -> ButtonSet {
        let mut held = self.held_except(bindings, &KEPT_IN_MENUS).intersection(MENU_DIRECTIONS);
        if self.is_held(MENU_ACCEPT) {
            held.insert(MENU_ACCEPT_BUTTON);
        }
        held
    }

    /// Whether the pad's Start is held, which pauses a fight.
    pub(super) fn pause_held(&self) -> bool {
        self.is_held(PAUSE)
    }

    /// Whether the pad's Select is held, which minimizes training's menu.
    pub(super) fn minimize_held(&self) -> bool {
        self.is_held(MINIMIZE)
    }

    /// Whether the pad's East is held, which goes back in menus.
    pub(super) fn menu_back_held(&self) -> bool {
        self.is_held(MENU_BACK)
    }

    fn held_except(&self, bindings: &ButtonBindings<PadInput>, kept: &[PadInput]) -> ButtonSet {
        let mut held = self.stick;
        for (button, input) in bindings.bound() {
            if !kept.contains(&input) && self.is_held(input) {
                held.insert(button);
            }
        }
        held
    }

    /// The first button pressed this frame, else the first stick direction the stick has
    /// reached since `previous_stick`.
    pub(super) fn first_pressed(&self, previous_stick: ButtonSet) -> Option<PadInput> {
        if let Some(button) = self.controller.first_pressed() {
            return Some(pad_input(button));
        }
        let reached = self.stick.difference(previous_stick);
        STICK_DIRECTIONS
            .iter()
            .find(|(_, direction)| reached.contains(*direction))
            .map(|(input, _)| *input)
    }

    fn is_held(&self, input: PadInput) -> bool {
        match controller_button(input) {
            Some(button) => counts_as_held(self.controller.button(button)),
            None => STICK_DIRECTIONS
                .iter()
                .any(|(direction, button)| *direction == input && self.stick.contains(*button)),
        }
    }
}

/// The directions the left stick of a pad points in, as player buttons: each axis counts past
/// the engine's own deadzone, strictly, as the engine's default pad mapping reads it. Nothing
/// for a pad that isn't connected.
fn stick_directions(controller: &ControllerSnapshot) -> ButtonSet {
    let mut directions = ButtonSet::EMPTY;
    if !controller.is_connected() {
        return directions;
    }
    let x = controller.axis(ControllerAxis::LeftX);
    // Y grows downward.
    let y = controller.axis(ControllerAxis::LeftY);
    if x < -LEFT_STICK_DEADZONE {
        directions.insert(PlayerButton::Left);
    }
    if x > LEFT_STICK_DEADZONE {
        directions.insert(PlayerButton::Right);
    }
    if y < -LEFT_STICK_DEADZONE {
        directions.insert(PlayerButton::Up);
    }
    if y > LEFT_STICK_DEADZONE {
        directions.insert(PlayerButton::Down);
    }
    directions
}

/// The engine's button for a pad input, none for a stick direction.
fn controller_button(input: PadInput) -> Option<ControllerButton> {
    let button = match input {
        PadInput::South => ControllerButton::South,
        PadInput::East => ControllerButton::East,
        PadInput::West => ControllerButton::West,
        PadInput::North => ControllerButton::North,
        PadInput::LeftShoulder => ControllerButton::LeftShoulder,
        PadInput::RightShoulder => ControllerButton::RightShoulder,
        PadInput::LeftTrigger => ControllerButton::LeftTrigger,
        PadInput::RightTrigger => ControllerButton::RightTrigger,
        PadInput::Select => ControllerButton::Select,
        PadInput::Start => ControllerButton::Start,
        PadInput::LeftStick => ControllerButton::LeftStick,
        PadInput::RightStick => ControllerButton::RightStick,
        PadInput::DpadUp => ControllerButton::DpadUp,
        PadInput::DpadDown => ControllerButton::DpadDown,
        PadInput::DpadLeft => ControllerButton::DpadLeft,
        PadInput::DpadRight => ControllerButton::DpadRight,
        PadInput::LeftStickLeft | PadInput::LeftStickRight | PadInput::LeftStickUp | PadInput::LeftStickDown => {
            return None
        }
    };
    Some(button)
}

/// The pad input of one of the engine's buttons.
fn pad_input(button: ControllerButton) -> PadInput {
    match button {
        ControllerButton::South => PadInput::South,
        ControllerButton::East => PadInput::East,
        ControllerButton::West => PadInput::West,
        ControllerButton::North => PadInput::North,
        ControllerButton::LeftShoulder => PadInput::LeftShoulder,
        ControllerButton::RightShoulder => PadInput::RightShoulder,
        ControllerButton::LeftTrigger => PadInput::LeftTrigger,
        ControllerButton::RightTrigger => PadInput::RightTrigger,
        ControllerButton::Select => PadInput::Select,
        ControllerButton::Start => PadInput::Start,
        ControllerButton::LeftStick => PadInput::LeftStick,
        ControllerButton::RightStick => PadInput::RightStick,
        ControllerButton::DpadUp => PadInput::DpadUp,
        ControllerButton::DpadDown => PadInput::DpadDown,
        ControllerButton::DpadLeft => PadInput::DpadLeft,
        ControllerButton::DpadRight => PadInput::DpadRight,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_pad_button_is_the_engine_button_of_the_same_name() {
        for button in ControllerButton::ALL {
            let input = pad_input(*button);
            assert_eq!(format!("{input:?}"), format!("{button:?}"));
            assert_eq!(controller_button(input), Some(*button));
        }
        let stick = PadInput::ALL
            .iter()
            .filter(|input| controller_button(**input).is_none());
        assert!(stick.copied().eq(STICK_DIRECTIONS.map(|(input, _)| input)));
    }
}
