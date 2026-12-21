//! [`PlayerControls`]: which keys and pad inputs drive a player's buttons, and whether the
//! keyboard and the pad are on.

use mugen_input::{ButtonBindings, KeyCode, PadInput};
use mugen_text::{FromValue, TextFile, ValueList, ValueSource};

/// The pad layout a player gets when `mugen.cfg` names no pad input, the same for both players,
/// each on their own pad. It follows Street Fighter II on the Super NES, the six-button layout
/// every pad can reach: the kicks (A, B) on the bottom face buttons and C on the right shoulder,
/// the punches (X, Y) on the top face buttons and Z on the left shoulder. The triggers stay free:
/// not every pad has them, and some pads' triggers don't read as the axes their mapping names.
/// Start is on Select, as the pad's Start pauses a fight. The D-pad moves; the left stick always
/// moves too, whatever the directions are bound to.
pub const DEFAULT_PAD_LAYOUT: ButtonBindings<PadInput> = ButtonBindings::new([
    Some(PadInput::DpadUp),
    Some(PadInput::DpadDown),
    Some(PadInput::DpadLeft),
    Some(PadInput::DpadRight),
    Some(PadInput::South),
    Some(PadInput::East),
    Some(PadInput::RightShoulder),
    Some(PadInput::West),
    Some(PadInput::North),
    Some(PadInput::LeftShoulder),
    Some(PadInput::Select),
]);

/// Each player's keys in the stock `mugen.cfg`, which are also what the key config screen's
/// "Default" sets: the arrows and `, . / l ; '` with Enter for the first player, and `W S A D`
/// and `F G H R T Y` with U for the second.
pub const DEFAULT_KEYS: [ButtonBindings<KeyCode>; 2] = [
    ButtonBindings::new([
        Some(KeyCode::ArrowUp),
        Some(KeyCode::ArrowDown),
        Some(KeyCode::ArrowLeft),
        Some(KeyCode::ArrowRight),
        Some(KeyCode::Comma),
        Some(KeyCode::Period),
        Some(KeyCode::Slash),
        Some(KeyCode::KeyL),
        Some(KeyCode::Semicolon),
        Some(KeyCode::Quote),
        Some(KeyCode::Enter),
    ]),
    ButtonBindings::new([
        Some(KeyCode::KeyW),
        Some(KeyCode::KeyS),
        Some(KeyCode::KeyA),
        Some(KeyCode::KeyD),
        Some(KeyCode::KeyF),
        Some(KeyCode::KeyG),
        Some(KeyCode::KeyH),
        Some(KeyCode::KeyR),
        Some(KeyCode::KeyT),
        Some(KeyCode::KeyY),
        Some(KeyCode::KeyU),
    ]),
];

/// `[Input] Pn.UseKeyboard` when it isn't written: the keys work, as the stock file writes 1.
/// Ikemen-GO has no such switch.
const KEYBOARD_ON_WHEN_UNWRITTEN: bool = true;
/// Whether a player's pad drives them before the saved settings say otherwise: it does. Our
/// own rule: a pad that connects works. `mugen.cfg`'s `[Input] Pn.Joystick.type`, whose comment in
/// the stock file says 0 is disabled, isn't read. Only the options screen switches a pad off, and
/// the saved settings keep that.
const PAD_ON_UNTIL_SWITCHED_OFF: bool = true;

/// Where one player's controls are in `mugen.cfg`, and in the saved settings.
pub(crate) struct PlayerKeys {
    pub(crate) keys_section: &'static str,
    pub(crate) pad_section: &'static str,
    pub(crate) use_keyboard: &'static str,
    pub(crate) pad_type: &'static str,
}

pub(crate) const PLAYER_KEYS: [PlayerKeys; 2] = [
    PlayerKeys {
        keys_section: "P1 Keys",
        pad_section: "P1 Joystick",
        use_keyboard: "P1.UseKeyboard",
        pad_type: "P1.Joystick.type",
    },
    PlayerKeys {
        keys_section: "P2 Keys",
        pad_section: "P2 Joystick",
        use_keyboard: "P2.UseKeyboard",
        pad_type: "P2.Joystick.type",
    },
];

/// Which keys and pad inputs drive one player's buttons, and whether their keyboard and pad are
/// on.
#[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
pub struct PlayerControls {
    /// `[Pn Keys]`.
    pub keys: ButtonBindings<KeyCode>,
    /// `[Pn Joystick]`.
    pub pad: ButtonBindings<PadInput>,
    /// `[Input] Pn.UseKeyboard` other than 0: the keys drive the player.
    pub keyboard_enabled: bool,
    /// The player's pad drives them: on unless the options screen switched it off, which the
    /// saved settings write as `[Input] Pn.Joystick.type = 0`. `mugen.cfg`'s is not read.
    pub pad_enabled: bool,
}

impl PlayerControls {
    /// One player's controls with no key bound: the default pad layout, keyboard and pad on.
    /// What controls start from before any file is read, and the base a test binds its own keys
    /// over. A `mugen.cfg` that writes no keys gives [`PlayerControls::STOCK`] instead.
    pub const UNWRITTEN: PlayerControls = PlayerControls {
        keys: ButtonBindings::UNBOUND,
        pad: DEFAULT_PAD_LAYOUT,
        keyboard_enabled: KEYBOARD_ON_WHEN_UNWRITTEN,
        pad_enabled: PAD_ON_UNTIL_SWITCHED_OFF,
    };

    /// Each player's controls in a `mugen.cfg` that writes none, and what each entry it leaves
    /// out takes: the player's stock keys ([`DEFAULT_KEYS`]), which the documentation gives as
    /// the default key configuration, on the default pad layout, keyboard and pad on. A button
    /// `[P1 Keys]` doesn't write, or every button of a missing `[P2 Keys]`, keeps its stock key.
    /// Follows Ikemen-GO, whose unwritten keys take its default configuration's.
    pub const STOCK: [PlayerControls; 2] = [
        PlayerControls {
            keys: DEFAULT_KEYS[0],
            ..PlayerControls::UNWRITTEN
        },
        PlayerControls {
            keys: DEFAULT_KEYS[1],
            ..PlayerControls::UNWRITTEN
        },
    ];

    /// Both players' controls, as `mugen.cfg` writes them over [`PlayerControls::STOCK`], with
    /// both pads on whatever its `Pn.Joystick.type` says.
    pub fn from_text(file: &TextFile) -> [PlayerControls; 2] {
        PlayerControls::read_over(&PlayerControls::STOCK, file).map(|controls| PlayerControls {
            pad_enabled: PAD_ON_UNTIL_SWITCHED_OFF,
            ..controls
        })
    }

    /// Both players' controls as `file` writes them, with each entry it doesn't write kept from
    /// `controls`. The pad switches are read too, as the saved settings write them;
    /// [`PlayerControls::from_text`] reads `mugen.cfg`, whose pad switches aren't.
    pub fn read_over(controls: &[PlayerControls; 2], file: &TextFile) -> [PlayerControls; 2] {
        std::array::from_fn(|player| controls[player].read(file, &PLAYER_KEYS[player]))
    }

    /// One player's controls as `file` writes them, with each entry it doesn't write kept from
    /// these:
    /// - Each key is a name (`KeyL`) or an SDL 1.2 number (`108`); 0, a blank value or a name or
    ///   number with no key leaves the button unbound.
    /// - Each pad input is a name (`South`, `LeftX-`). The stock file writes bare numbers
    ///   there, which nothing documents, so such a number, or a value that isn't read, takes
    ///   [`DEFAULT_PAD_LAYOUT`]'s input. A blank value, 0 or a negative number leaves the
    ///   button unbound.
    fn read(&self, file: &TextFile, names: &PlayerKeys) -> PlayerControls {
        let keys = file.section_or_empty(names.keys_section);
        let pad = file.section_or_empty(names.pad_section);
        let input = file.section_or_empty("Input");
        PlayerControls {
            keys: ButtonBindings::from_fn(|button| match keys.raw(button.config_name()) {
                Some(_) => keys.get(button.config_name()),
                None => self.keys.input(button),
            }),
            pad: ButtonBindings::from_fn(|button| {
                pad.get::<PadEntry>(button.config_name())
                    .map_or(self.pad.input(button), |entry| {
                        entry.input(DEFAULT_PAD_LAYOUT.input(button))
                    })
            }),
            keyboard_enabled: input.get_or(names.use_keyboard, self.keyboard_enabled),
            pad_enabled: input.get_or(names.pad_type, self.pad_enabled),
        }
    }
}

impl Default for PlayerControls {
    /// [`PlayerControls::UNWRITTEN`].
    fn default() -> Self {
        PlayerControls::UNWRITTEN
    }
}

/// What a `[Pn Joystick]` entry says.
#[derive(Clone, Copy, PartialEq, Eq, Debug)]
enum PadEntry {
    Input(PadInput),
    /// Bound to nothing: a blank value, as the saved settings write an unbound button, or a
    /// number under [`FIRST_PAD_CONTROL`].
    Unbound,
    /// A bare number, as the stock file writes them, or a value that is neither a name nor a
    /// number.
    DeviceCode,
}

/// The first of the bare numbers for a pad's controls: 0 or a negative number is no control, and
/// the button is bound to nothing. Our own rule: nothing documents those numbers.
const FIRST_PAD_CONTROL: i32 = 1;

impl PadEntry {
    /// The input this entry binds, given the default layout's.
    fn input(self, default: Option<PadInput>) -> Option<PadInput> {
        match self {
            PadEntry::Input(input) => Some(input),
            PadEntry::Unbound => None,
            PadEntry::DeviceCode => default,
        }
    }
}

impl FromValue for PadEntry {
    fn from_value(value: &str) -> Option<Self> {
        if let Some(input) = PadInput::from_value(value) {
            return Some(PadEntry::Input(input));
        }
        if value.trim().is_empty() {
            return Some(PadEntry::Unbound);
        }
        Some(match ValueList::new(value).integer(0) {
            Some(number) if number < FIRST_PAD_CONTROL => PadEntry::Unbound,
            _ => PadEntry::DeviceCode,
        })
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use mugen_input::PlayerButton;

    fn controls(text: &str) -> [PlayerControls; 2] {
        PlayerControls::from_text(&TextFile::parse(text))
    }

    #[test]
    fn the_default_layout_is_six_buttons_on_the_face_and_shoulders_with_start_on_select() {
        let layout = |button| DEFAULT_PAD_LAYOUT.input(button);
        assert_eq!(layout(PlayerButton::Up), Some(PadInput::DpadUp));
        assert_eq!(layout(PlayerButton::Down), Some(PadInput::DpadDown));
        assert_eq!(layout(PlayerButton::Left), Some(PadInput::DpadLeft));
        assert_eq!(layout(PlayerButton::Right), Some(PadInput::DpadRight));
        assert_eq!(layout(PlayerButton::A), Some(PadInput::South));
        assert_eq!(layout(PlayerButton::B), Some(PadInput::East));
        assert_eq!(layout(PlayerButton::C), Some(PadInput::RightShoulder));
        assert_eq!(layout(PlayerButton::X), Some(PadInput::West));
        assert_eq!(layout(PlayerButton::Y), Some(PadInput::North));
        assert_eq!(layout(PlayerButton::Z), Some(PadInput::LeftShoulder));
        assert_eq!(
            layout(PlayerButton::Start),
            Some(PadInput::Select),
            "the pad's Start pauses"
        );
        let bound: Vec<PadInput> = DEFAULT_PAD_LAYOUT.bound().map(|(_, input)| input).collect();
        for free in [PadInput::Start, PadInput::LeftTrigger, PadInput::RightTrigger] {
            assert!(!bound.contains(&free), "{free:?} is left free");
        }
    }

    #[test]
    fn the_default_keys_are_the_stock_files() {
        let stock = controls(
            "[P1 Keys]\nJump = 273\nCrouch = 274\nLeft = 276\nRight = 275\nA = 44\nB = 46\nC = 47\n\
             X = 108\nY = 59\nZ = 39\nStart = 13\n\
             [P2 Keys]\nJump = 119\nCrouch = 115\nLeft = 97\nRight = 100\nA = 102\nB = 103\nC = 104\n\
             X = 114\nY = 116\nZ = 121\nStart = 117\n",
        );
        assert_eq!(stock[0].keys, DEFAULT_KEYS[0]);
        assert_eq!(stock[1].keys, DEFAULT_KEYS[1]);
    }

    #[test]
    fn keys_are_names_or_numbers() {
        let read = controls("[P1 Keys]\nJump = ArrowUp\nCrouch = 274\nA = KeyL\nB = 0\nC =\nX = Nothing\nStart = 13\n");
        let keys = read[0].keys;
        assert_eq!(keys.input(PlayerButton::Up), Some(KeyCode::ArrowUp));
        assert_eq!(keys.input(PlayerButton::Down), Some(KeyCode::ArrowDown));
        assert_eq!(keys.input(PlayerButton::A), Some(KeyCode::KeyL));
        assert_eq!(keys.input(PlayerButton::B), None, "0 is no key");
        assert_eq!(keys.input(PlayerButton::C), None, "blank is no key");
        assert_eq!(keys.input(PlayerButton::X), None, "no key has that name");
        assert_eq!(keys.input(PlayerButton::Start), Some(KeyCode::Enter));
        assert_eq!(
            keys.input(PlayerButton::Left),
            Some(KeyCode::ArrowLeft),
            "a button that isn't written keeps its stock key"
        );
        assert_eq!(keys.input(PlayerButton::Y), DEFAULT_KEYS[0].input(PlayerButton::Y));
        assert_eq!(
            read[1].keys, DEFAULT_KEYS[1],
            "no [P2 Keys]: the second player's stock keys"
        );
        let only_start = controls("[P1 Keys]\nStart = 13\n");
        for button in PlayerButton::ALL {
            assert_eq!(
                only_start[0].keys.input(button),
                DEFAULT_KEYS[0].input(button),
                "{button:?}"
            );
        }
    }

    #[test]
    fn pad_inputs_are_names_and_numbers_take_the_default() {
        let read = controls(
            "[P1 Joystick]\nJump = LeftY-\nCrouch = 10\nLeft = 0\nRight = -3\nA = West\nB =\nC = Nothing\n\
             X = 7.5\n",
        );
        let pad = read[0].pad;
        assert_eq!(pad.input(PlayerButton::Up), Some(PadInput::LeftStickUp), "a name");
        assert_eq!(
            pad.input(PlayerButton::Down),
            DEFAULT_PAD_LAYOUT.input(PlayerButton::Down),
            "a device's number takes the default"
        );
        assert_eq!(pad.input(PlayerButton::Left), None, "0 is no control");
        assert_eq!(pad.input(PlayerButton::Right), None, "nor is a negative number");
        assert_eq!(pad.input(PlayerButton::A), Some(PadInput::West));
        assert_eq!(pad.input(PlayerButton::B), None, "blank is bound to nothing");
        assert_eq!(
            pad.input(PlayerButton::C),
            DEFAULT_PAD_LAYOUT.input(PlayerButton::C),
            "a value that isn't read takes the default"
        );
        assert_eq!(pad.input(PlayerButton::X), DEFAULT_PAD_LAYOUT.input(PlayerButton::X));
        for button in [PlayerButton::Y, PlayerButton::Z, PlayerButton::Start] {
            assert_eq!(pad.input(button), DEFAULT_PAD_LAYOUT.input(button), "not written");
        }
        assert_eq!(read[1].pad, DEFAULT_PAD_LAYOUT, "no section, the default layout");
    }

    #[test]
    fn the_stock_pad_numbers_give_the_default_layout() {
        let read = controls(
            "[P1 Joystick]\nJump = 9\nCrouch = 10\nLeft = 11\nRight = 12\nA = 13\nB = 14\nC = 20\n\
             X = 15\nY = 16\nZ = 18\nStart = 24\n\
             [P2 Joystick]\nJump = 41\nCrouch = 42\nLeft = 43\nRight = 44\nA = 46\nB = 47\nC = 52\n\
             X = 45\nY = 48\nZ = 50\nStart = 54\n",
        );
        assert_eq!(read[0].pad, DEFAULT_PAD_LAYOUT);
        assert_eq!(read[1].pad, DEFAULT_PAD_LAYOUT);
    }

    const SWITCHES: &str =
        "[Input]\nP1.UseKeyboard = 0\nP1.Joystick.type = 1\nP2.UseKeyboard = 1\nP2.Joystick.type = 0\n";

    #[test]
    fn reads_the_keyboard_switches_and_leaves_every_pad_on() {
        let read = controls(SWITCHES);
        assert!(!read[0].keyboard_enabled);
        assert!(read[1].keyboard_enabled);
        assert!(read[0].pad_enabled);
        assert!(
            read[1].pad_enabled,
            "a game's Joystick.type = 0 doesn't switch the pad off"
        );
    }

    #[test]
    fn read_over_reads_the_pad_switches_as_the_saved_settings_write_them() {
        let read = PlayerControls::read_over(&[PlayerControls::UNWRITTEN; 2], &TextFile::parse(SWITCHES));
        assert!(!read[0].keyboard_enabled);
        assert!(read[0].pad_enabled);
        assert!(read[1].keyboard_enabled);
        assert!(!read[1].pad_enabled);
        let types = PlayerControls::read_over(
            &[PlayerControls::UNWRITTEN; 2],
            &TextFile::parse("[Input]\nP1.Joystick.type = 2\n"),
        );
        assert!(types[0].pad_enabled, "any type but 0 is on");
    }

    #[test]
    fn unwritten_switches_are_on() {
        for player in controls("") {
            assert!(player.keyboard_enabled, "the keys work");
            assert!(player.pad_enabled, "pads work unless switched off");
        }
        let unwritten = PlayerControls::default();
        assert_eq!(
            (unwritten.pad, unwritten.keyboard_enabled, unwritten.pad_enabled),
            (DEFAULT_PAD_LAYOUT, true, true)
        );
        assert_eq!(unwritten.keys, ButtonBindings::UNBOUND, "no key before a file is read");
        let read = controls("");
        assert_eq!(
            [read[0].keys, read[1].keys],
            DEFAULT_KEYS,
            "a file with no keys: the stock ones"
        );
        assert_eq!(read, PlayerControls::STOCK);
    }
}
