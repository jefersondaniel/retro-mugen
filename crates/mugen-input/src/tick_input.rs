//! The input of one tick: what each player holds, and what changed since
//! the previous tick. Screens and, later, the command parser read only
//! this, never the keyboard, so the same held buttons always give the same
//! result and a replay only needs the held buttons of each tick.

use crate::{ButtonSet, FrameInput, FunctionKey, InputSource, PlayerButton, FUNCTION_KEY_COUNT};

/// One player's buttons on one tick.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct PlayerInput {
    pub held: ButtonSet,
    /// Held now, and not on the previous tick.
    pub pressed: ButtonSet,
    /// Held on the previous tick, and not now.
    pub released: ButtonSet,
}

impl PlayerInput {
    /// The input of the next tick, given the buttons held on it.
    pub fn next(&self, held: ButtonSet) -> PlayerInput {
        PlayerInput {
            held,
            pressed: held.difference(self.held),
            released: self.held.difference(held),
        }
    }

    pub fn is_held(&self, button: PlayerButton) -> bool {
        self.held.contains(button)
    }

    pub fn was_pressed(&self, button: PlayerButton) -> bool {
        self.pressed.contains(button)
    }
}

/// A key that is not a player button, such as Esc, which M.U.G.E.N
/// hard-wires to leaving a screen.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct SystemButton {
    pub held: bool,
    /// Held now, and not on the previous tick.
    pub pressed: bool,
}

impl SystemButton {
    pub fn next(&self, held: bool) -> SystemButton {
        SystemButton {
            held,
            pressed: held && !self.held,
        }
    }
}

/// The input of every player on one tick.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug, Default)]
pub struct TickInput {
    pub players: [PlayerInput; 2],
    /// Esc.
    pub exit: SystemButton,
    /// Any pad's East, which menus read as the back button.
    pub menu_back: SystemButton,
    /// The East of each player's own pad: where two people play with a pad each, a screen
    /// that only one of them goes back from reads theirs, and a paused fight is left with
    /// the East of the pad that paused it.
    pub pad_back: [SystemButton; 2],
    /// Pause, from whatever pauses: the keyboard's Pause, a host's menu button or any pad's
    /// Start.
    pub pause: SystemButton,
    /// The Start of each player's own pad, which says who paused when a pad did.
    pub pad_pause: [SystemButton; 2],
    /// Scroll Lock: one tick's step while paused.
    pub step: SystemButton,
    /// M, or any pad's Select: minimizes training's menu while paused, and brings it back.
    pub minimize: SystemButton,
    /// Ctrl+D: the debug display.
    pub debug: SystemButton,
    /// F1 to F4, in [`FunctionKey::ALL`]'s order.
    pub function_keys: [SystemButton; FUNCTION_KEY_COUNT],
    /// The first key, pad button or stick direction pressed on this tick, for a screen that
    /// asks what a button should be bound to. Only the tick its frame first runs has it.
    pub first_pressed: Option<InputSource>,
}

impl TickInput {
    /// The input of the next tick, with Pause let go.
    pub fn next(&self, held: [ButtonSet; 2], exit_held: bool) -> TickInput {
        self.next_frame(FrameInput {
            held,
            exit_held,
            ..FrameInput::NONE
        })
    }

    /// The input of the next tick, given what a frame held.
    pub fn next_frame(&self, frame: FrameInput) -> TickInput {
        TickInput {
            players: [self.players[0].next(frame.held[0]), self.players[1].next(frame.held[1])],
            exit: self.exit.next(frame.exit_held),
            menu_back: self.menu_back.next(frame.menu_back_held),
            pad_back: std::array::from_fn(|player| self.pad_back[player].next(frame.pad_back_held[player])),
            pause: self.pause.next(frame.pause_held),
            pad_pause: std::array::from_fn(|player| self.pad_pause[player].next(frame.pad_pause_held[player])),
            step: self.step.next(frame.step_held),
            minimize: self.minimize.next(frame.minimize_held),
            debug: self.debug.next(frame.debug_held),
            function_keys: FunctionKey::ALL
                .map(|key| self.function_keys[key.index()].next(frame.function_keys_held.contains(key))),
            first_pressed: frame.first_pressed,
        }
    }

    /// This input, as menus read it, with the back button of `fight_input`, the same tick as
    /// a fight reads it: the host's alone. For a screen a pad's East doesn't go back from by
    /// itself: the title, where it does nothing, and the screens that read whose pad pressed
    /// it from [`TickInput::pad_back`].
    pub fn with_exit_of(self, fight_input: &TickInput) -> TickInput {
        TickInput {
            exit: fight_input.exit,
            ..self
        }
    }

    /// The function key `key` on this tick.
    pub fn function_key(&self, key: FunctionKey) -> SystemButton {
        self.function_keys[key.index()]
    }

    /// Whether any player pressed the button on this tick.
    pub fn any_pressed(&self, button: PlayerButton) -> bool {
        self.players.iter().any(|player| player.was_pressed(button))
    }

    /// Whether anyone pressed a key or button that menus follow on this tick: one of a player's, a
    /// function key, Esc, a pad's East or Pause.
    pub fn any_key_pressed(&self) -> bool {
        self.exit.pressed
            || self.menu_back.pressed
            || self.pause.pressed
            || self.function_keys.iter().any(|key| key.pressed)
            || PlayerButton::ALL.iter().any(|&button| self.any_pressed(button))
    }

    pub fn any_held(&self, button: PlayerButton) -> bool {
        self.players.iter().any(|player| player.is_held(button))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn pressed_and_released_come_from_the_previous_tick() {
        let first = PlayerInput::default().next(ButtonSet::EMPTY.with(PlayerButton::A));
        assert!(first.was_pressed(PlayerButton::A));
        let second = first.next(ButtonSet::EMPTY.with(PlayerButton::A).with(PlayerButton::Up));
        assert!(!second.was_pressed(PlayerButton::A));
        assert!(second.was_pressed(PlayerButton::Up));
        let third = second.next(ButtonSet::EMPTY);
        assert!(third.released.contains(PlayerButton::A));
    }

    #[test]
    fn a_function_key_is_pressed_on_the_tick_it_goes_down() {
        use crate::FunctionKeySet;
        let frame = |held: FunctionKeySet| FrameInput {
            function_keys_held: held,
            ..FrameInput::NONE
        };
        let f2 = FunctionKeySet::EMPTY.with(FunctionKey::F2);
        let first = TickInput::default().next_frame(frame(f2));
        assert!(first.function_key(FunctionKey::F2).pressed);
        assert!(!first.function_key(FunctionKey::F1).held);
        let second = first.next_frame(frame(f2));
        assert!(second.function_key(FunctionKey::F2).held);
        assert!(!second.function_key(FunctionKey::F2).pressed);
    }

    #[test]
    fn a_pads_start_and_east_are_pressed_for_the_player_whose_pad_it_is() {
        let second_pauses = FrameInput {
            pause_held: true,
            pad_pause_held: [false, true],
            ..FrameInput::NONE
        };
        let first = TickInput::default().next_frame(second_pauses);
        assert!(first.pause.pressed);
        assert_eq!(first.pad_pause.map(|start| start.pressed), [false, true]);
        let both_go_back = FrameInput {
            menu_back_held: true,
            pad_back_held: [true, true],
            ..second_pauses
        };
        let second = first.next_frame(both_go_back);
        assert!(!second.pause.pressed && second.pad_pause[1].held, "still held");
        assert_eq!(second.pad_back.map(|east| east.pressed), [true, true]);
        // One person's East held doesn't hide the other's press, as it would in one flag.
        let first_lets_go = FrameInput {
            pad_back_held: [false, true],
            ..both_go_back
        };
        let first_presses_again = second.next_frame(first_lets_go).next_frame(both_go_back);
        assert!(!first_presses_again.menu_back.pressed);
        assert_eq!(first_presses_again.pad_back.map(|east| east.pressed), [true, false]);
        assert_eq!(
            second.next([ButtonSet::EMPTY; 2], false).pad_back,
            [SystemButton::default(); 2]
        );
    }

    #[test]
    fn the_first_press_is_the_frames_own() {
        use crate::KeyCode;
        let space = FrameInput {
            first_pressed: Some(InputSource::Key(KeyCode::Space)),
            ..FrameInput::NONE
        };
        let first = TickInput::default().next_frame(space);
        assert_eq!(first.first_pressed, space.first_pressed);
        assert_eq!(first.next_frame(FrameInput::NONE).first_pressed, None, "not carried on");
        assert_eq!(first.next([ButtonSet::EMPTY; 2], false).first_pressed, None);
    }
}
