//! [`ButtonBindings`]: what drives each of a player's buttons, from one kind of device.

use crate::PlayerButton;

/// What drives each of a player's buttons: a key, or something on a pad. A button may be
/// unbound. It is a small `Copy` table, one entry per button.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct ButtonBindings<T> {
    inputs: [Option<T>; PlayerButton::COUNT],
}

impl<T: Copy> ButtonBindings<T> {
    /// No button bound.
    pub const UNBOUND: Self = Self {
        inputs: [None; PlayerButton::COUNT],
    };

    /// The bindings of every button, in [`PlayerButton::ALL`]'s order.
    pub const fn new(inputs: [Option<T>; PlayerButton::COUNT]) -> Self {
        Self { inputs }
    }

    /// The bindings `input` gives each button.
    pub fn from_fn(mut input: impl FnMut(PlayerButton) -> Option<T>) -> Self {
        Self {
            inputs: PlayerButton::ALL.map(&mut input),
        }
    }

    /// What drives `button`, if anything.
    pub fn input(&self, button: PlayerButton) -> Option<T> {
        self.inputs[button.index()]
    }

    /// Makes `input` drive `button`, or nothing.
    pub fn bind(&mut self, button: PlayerButton, input: Option<T>) {
        self.inputs[button.index()] = input;
    }

    /// Each bound button with what drives it.
    pub fn bound(&self) -> impl Iterator<Item = (PlayerButton, T)> + '_ {
        PlayerButton::ALL
            .iter()
            .filter_map(|&button| Some((button, self.input(button)?)))
    }
}

impl<T: Copy> Default for ButtonBindings<T> {
    fn default() -> Self {
        Self::UNBOUND
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::KeyCode;

    #[test]
    fn binds_and_unbinds_buttons() {
        let mut bindings = ButtonBindings::UNBOUND;
        bindings.bind(PlayerButton::A, Some(KeyCode::Comma));
        bindings.bind(PlayerButton::Start, Some(KeyCode::Enter));
        assert_eq!(bindings.input(PlayerButton::A), Some(KeyCode::Comma));
        assert_eq!(bindings.input(PlayerButton::B), None);
        assert_eq!(
            bindings.bound().collect::<Vec<_>>(),
            [(PlayerButton::A, KeyCode::Comma), (PlayerButton::Start, KeyCode::Enter)]
        );
        bindings.bind(PlayerButton::A, None);
        assert_eq!(bindings.bound().count(), 1);
    }
}
