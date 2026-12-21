//! [`PadInput`]: a pad's buttons and stick directions, named by where they are on the pad.

use mugen_text::FromValue;

/// Declares [`PadInput`] with each input's name.
macro_rules! pad_inputs {
    ($($(#[$doc:meta])* $input:ident => $name:literal,)*) => {
        /// Something on a pad that a player button can be bound to: one of the 16 buttons of the
        /// W3C standard layout, named by position so the name means the same on every pad, or a
        /// direction of the left stick.
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub enum PadInput {
            $($(#[$doc])* $input,)*
        }

        impl PadInput {
            /// Every input: the buttons, then the stick's directions.
            pub const ALL: &'static [PadInput] = &[$(PadInput::$input,)*];

            /// The input's name, as written in files: `South`, `RightTrigger`, `LeftX-`…
            pub const fn name(self) -> &'static str {
                match self {
                    $(PadInput::$input => $name,)*
                }
            }
        }
    };
}

pad_inputs! {
    /// The bottom face button (Xbox A, PlayStation Cross).
    South => "South",
    /// The right face button (Xbox B, PlayStation Circle).
    East => "East",
    /// The left face button (Xbox X, PlayStation Square).
    West => "West",
    /// The top face button (Xbox Y, PlayStation Triangle).
    North => "North",
    /// The upper left shoulder button (L1, LB).
    LeftShoulder => "LeftShoulder",
    /// The upper right shoulder button (R1, RB).
    RightShoulder => "RightShoulder",
    /// The lower left shoulder button (L2, LT), pressed or not.
    LeftTrigger => "LeftTrigger",
    /// The lower right shoulder button (R2, RT), pressed or not.
    RightTrigger => "RightTrigger",
    /// The left centre button (Back, View, Share, Select).
    Select => "Select",
    /// The right centre button (Start, Menu, Options).
    Start => "Start",
    /// Pressing the left stick in.
    LeftStick => "LeftStick",
    /// Pressing the right stick in.
    RightStick => "RightStick",
    DpadUp => "DpadUp",
    DpadDown => "DpadDown",
    DpadLeft => "DpadLeft",
    DpadRight => "DpadRight",
    /// The left stick pushed left.
    LeftStickLeft => "LeftX-",
    /// The left stick pushed right.
    LeftStickRight => "LeftX+",
    /// The left stick pushed up.
    LeftStickUp => "LeftY-",
    /// The left stick pushed down.
    LeftStickDown => "LeftY+",
}

impl PadInput {
    /// What the key config screen shows for the input, short enough for its columns: the
    /// shoulders and stick clicks as the numbered names most pads print (`L1`, `R2`, `L3`), the
    /// directions as `D-Up` (the D-pad) and `LS-Up` (the left stick), short enough to sit beside
    /// the longest entry name, `Right`. Files write [`name`](Self::name), never this.
    pub const fn label(self) -> &'static str {
        match self {
            PadInput::South => "South",
            PadInput::East => "East",
            PadInput::West => "West",
            PadInput::North => "North",
            PadInput::LeftShoulder => "L1",
            PadInput::RightShoulder => "R1",
            PadInput::LeftTrigger => "L2",
            PadInput::RightTrigger => "R2",
            PadInput::Select => "Select",
            PadInput::Start => "Start",
            PadInput::LeftStick => "L3",
            PadInput::RightStick => "R3",
            PadInput::DpadUp => "D-Up",
            PadInput::DpadDown => "D-Down",
            PadInput::DpadLeft => "D-Left",
            PadInput::DpadRight => "D-Right",
            PadInput::LeftStickLeft => "LS-Left",
            PadInput::LeftStickRight => "LS-Right",
            PadInput::LeftStickUp => "LS-Up",
            PadInput::LeftStickDown => "LS-Down",
        }
    }

    /// The input with this name, in any case.
    pub fn from_name(name: &str) -> Option<PadInput> {
        PadInput::ALL
            .iter()
            .copied()
            .find(|input| input.name().eq_ignore_ascii_case(name))
    }

    /// Whether this is a direction of the left stick rather than a button.
    pub const fn is_stick_direction(self) -> bool {
        matches!(
            self,
            PadInput::LeftStickLeft | PadInput::LeftStickRight | PadInput::LeftStickUp | PadInput::LeftStickDown
        )
    }
}

/// An input by its name. Absent for anything else, numbers included.
impl FromValue for PadInput {
    fn from_value(value: &str) -> Option<Self> {
        PadInput::from_name(value.trim())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn names_read_back_as_their_inputs() {
        for input in PadInput::ALL {
            assert_eq!(PadInput::from_name(input.name()), Some(*input), "{input:?}");
        }
        assert_eq!(PadInput::ALL.len(), 20);
    }

    #[test]
    fn stick_directions_have_axis_names() {
        assert_eq!(PadInput::LeftStickLeft.name(), "LeftX-");
        assert_eq!(PadInput::LeftStickRight.name(), "LeftX+");
        assert_eq!(PadInput::LeftStickUp.name(), "LeftY-");
        assert_eq!(PadInput::LeftStickDown.name(), "LeftY+");
        assert!(PadInput::LeftStickDown.is_stick_direction());
        assert!(
            !PadInput::LeftStick.is_stick_direction(),
            "pressing the stick in is a button"
        );
        let buttons = PadInput::ALL.iter().filter(|input| !input.is_stick_direction()).count();
        assert_eq!(buttons, 16);
    }

    #[test]
    fn a_value_is_a_name() {
        assert_eq!(PadInput::from_value(" righttrigger "), Some(PadInput::RightTrigger));
        assert_eq!(PadInput::from_value("9"), None, "a number names nothing");
        assert_eq!(PadInput::from_value(""), None);
    }
}
