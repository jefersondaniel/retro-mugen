//! The keys a player can bind, with two ways of writing them.
//!
//! - **Names**, the W3C `KeyboardEvent.code` of each key (`ArrowUp`, `KeyL`, `Comma`): they name
//!   the physical key, whatever the keyboard's layout, and read the same on every host. They are
//!   what retro-mugen writes, and what `mugen.cfg` may write instead of numbers.
//! - **`mugen.cfg` numbers**, SDL 1.2 key symbols: printable keys are their ASCII code (`a` is
//!   97, Enter is 13), and other keys follow from 256 (keypad 256 to 272, arrows 273 to 276, F1
//!   at 282, locks and modifiers 300 to 312). A key symbol names the character a key types on
//!   the machine that wrote the file, so on layouts other than US QWERTY a file can point at a
//!   different physical key than the one its author pressed.

use mugen_text::{FromValue, ValueList};

/// Declares [`KeyCode`] with each key's name: the variant's own, which is its W3C code.
macro_rules! key_codes {
    ($($key:ident,)*) => {
        /// A keyboard key a player can bind, named by its W3C `KeyboardEvent.code`.
        #[derive(Clone, Copy, PartialEq, Eq, Hash, Debug)]
        pub enum KeyCode {
            $($key,)*
        }

        impl KeyCode {
            /// Every key.
            pub const ALL: &'static [KeyCode] = &[$(KeyCode::$key,)*];

            /// The key's W3C `KeyboardEvent.code`, such as `"ArrowUp"` or `"KeyL"`.
            pub const fn name(self) -> &'static str {
                match self {
                    $(KeyCode::$key => stringify!($key),)*
                }
            }
        }
    };
}

key_codes! {
    Backspace, Tab, Enter, Escape, Space, Quote, Comma, Minus, Period, Slash,
    Digit0, Digit1, Digit2, Digit3, Digit4, Digit5, Digit6, Digit7, Digit8, Digit9,
    Semicolon, Equal, BracketLeft, Backslash, BracketRight, Backquote,
    KeyA, KeyB, KeyC, KeyD, KeyE, KeyF, KeyG, KeyH, KeyI, KeyJ, KeyK, KeyL, KeyM,
    KeyN, KeyO, KeyP, KeyQ, KeyR, KeyS, KeyT, KeyU, KeyV, KeyW, KeyX, KeyY, KeyZ,
    Delete,
    Numpad0, Numpad1, Numpad2, Numpad3, Numpad4, Numpad5, Numpad6, Numpad7, Numpad8, Numpad9,
    NumpadDecimal, NumpadDivide, NumpadMultiply, NumpadSubtract, NumpadAdd, NumpadEnter, NumpadEqual,
    ArrowUp, ArrowDown, ArrowRight, ArrowLeft,
    Insert, Home, End, PageUp, PageDown,
    F1, F2, F3, F4, F5, F6, F7, F8, F9, F10, F11, F12, F13, F14, F15,
    NumLock, CapsLock, ScrollLock,
    ShiftRight, ShiftLeft, ControlRight, ControlLeft, AltRight, AltLeft, MetaRight, MetaLeft,
    Pause, PrintScreen, ContextMenu,
}

/// The digit keys, in the order of their numbers.
const DIGITS: [KeyCode; 10] = [
    KeyCode::Digit0,
    KeyCode::Digit1,
    KeyCode::Digit2,
    KeyCode::Digit3,
    KeyCode::Digit4,
    KeyCode::Digit5,
    KeyCode::Digit6,
    KeyCode::Digit7,
    KeyCode::Digit8,
    KeyCode::Digit9,
];

/// The letter keys, from A to Z.
const LETTERS: [KeyCode; 26] = [
    KeyCode::KeyA,
    KeyCode::KeyB,
    KeyCode::KeyC,
    KeyCode::KeyD,
    KeyCode::KeyE,
    KeyCode::KeyF,
    KeyCode::KeyG,
    KeyCode::KeyH,
    KeyCode::KeyI,
    KeyCode::KeyJ,
    KeyCode::KeyK,
    KeyCode::KeyL,
    KeyCode::KeyM,
    KeyCode::KeyN,
    KeyCode::KeyO,
    KeyCode::KeyP,
    KeyCode::KeyQ,
    KeyCode::KeyR,
    KeyCode::KeyS,
    KeyCode::KeyT,
    KeyCode::KeyU,
    KeyCode::KeyV,
    KeyCode::KeyW,
    KeyCode::KeyX,
    KeyCode::KeyY,
    KeyCode::KeyZ,
];

/// The keypad's digit keys, in the order of their numbers.
const KEYPAD_DIGITS: [KeyCode; 10] = [
    KeyCode::Numpad0,
    KeyCode::Numpad1,
    KeyCode::Numpad2,
    KeyCode::Numpad3,
    KeyCode::Numpad4,
    KeyCode::Numpad5,
    KeyCode::Numpad6,
    KeyCode::Numpad7,
    KeyCode::Numpad8,
    KeyCode::Numpad9,
];

/// The function keys, from F1 to F15.
const FUNCTION_KEYS: [KeyCode; 15] = [
    KeyCode::F1,
    KeyCode::F2,
    KeyCode::F3,
    KeyCode::F4,
    KeyCode::F5,
    KeyCode::F6,
    KeyCode::F7,
    KeyCode::F8,
    KeyCode::F9,
    KeyCode::F10,
    KeyCode::F11,
    KeyCode::F12,
    KeyCode::F13,
    KeyCode::F14,
    KeyCode::F15,
];

/// Ranges and anchors of the SDL 1.2 key symbol numbers.
const DIGIT_ZERO: i32 = b'0' as i32;
const DIGIT_NINE: i32 = b'9' as i32;
const LETTER_A: i32 = b'a' as i32;
const LETTER_Z: i32 = b'z' as i32;
const KEYPAD_ZERO: i32 = 256;
const KEYPAD_NINE: i32 = 265;
const FUNCTION_ONE: i32 = 282;
const FUNCTION_FIFTEEN: i32 = 296;

/// The prefixes a W3C name puts before what the key shows: `KeyL`, `Digit1`, `ArrowUp`. A
/// label drops them, so the name fits a column of the key config screen.
const LABEL_PREFIXES: [&str; 3] = ["Key", "Digit", "Arrow"];

impl KeyCode {
    /// What the key config screen shows for the key: its name without the prefix of letters,
    /// digits and arrows (`L`, `1`, `Up`), and the whole name for every other key (`Comma`,
    /// `Enter`). Files write [`name`](Self::name), never this.
    pub fn label(self) -> &'static str {
        let name = self.name();
        LABEL_PREFIXES
            .iter()
            .find_map(|prefix| name.strip_prefix(prefix))
            .unwrap_or(name)
    }

    /// The key with this W3C name, such as `ArrowUp`, in any case.
    pub fn from_name(name: &str) -> Option<KeyCode> {
        KeyCode::ALL
            .iter()
            .copied()
            .find(|key| key.name().eq_ignore_ascii_case(name))
    }

    /// Reads the key code numbers `mugen.cfg` uses (`Jump = 273` is the up
    /// arrow). Absent for 0 (no key) and for codes with no key here.
    pub fn from_config_code(code: i32) -> Option<KeyCode> {
        let key = match code {
            8 => KeyCode::Backspace,
            9 => KeyCode::Tab,
            13 => KeyCode::Enter,
            19 => KeyCode::Pause,
            27 => KeyCode::Escape,
            32 => KeyCode::Space,
            39 => KeyCode::Quote,
            44 => KeyCode::Comma,
            45 => KeyCode::Minus,
            46 => KeyCode::Period,
            47 => KeyCode::Slash,
            DIGIT_ZERO..=DIGIT_NINE => DIGITS[(code - DIGIT_ZERO) as usize],
            59 => KeyCode::Semicolon,
            61 => KeyCode::Equal,
            91 => KeyCode::BracketLeft,
            92 => KeyCode::Backslash,
            93 => KeyCode::BracketRight,
            96 => KeyCode::Backquote,
            LETTER_A..=LETTER_Z => LETTERS[(code - LETTER_A) as usize],
            127 => KeyCode::Delete,
            KEYPAD_ZERO..=KEYPAD_NINE => KEYPAD_DIGITS[(code - KEYPAD_ZERO) as usize],
            266 => KeyCode::NumpadDecimal,
            267 => KeyCode::NumpadDivide,
            268 => KeyCode::NumpadMultiply,
            269 => KeyCode::NumpadSubtract,
            270 => KeyCode::NumpadAdd,
            271 => KeyCode::NumpadEnter,
            272 => KeyCode::NumpadEqual,
            273 => KeyCode::ArrowUp,
            274 => KeyCode::ArrowDown,
            275 => KeyCode::ArrowRight,
            276 => KeyCode::ArrowLeft,
            277 => KeyCode::Insert,
            278 => KeyCode::Home,
            279 => KeyCode::End,
            280 => KeyCode::PageUp,
            281 => KeyCode::PageDown,
            FUNCTION_ONE..=FUNCTION_FIFTEEN => FUNCTION_KEYS[(code - FUNCTION_ONE) as usize],
            300 => KeyCode::NumLock,
            301 => KeyCode::CapsLock,
            302 => KeyCode::ScrollLock,
            303 => KeyCode::ShiftRight,
            304 => KeyCode::ShiftLeft,
            305 => KeyCode::ControlRight,
            306 => KeyCode::ControlLeft,
            307 => KeyCode::AltRight,
            308 => KeyCode::AltLeft,
            // 309 and 310 are right and left Meta, 311 and 312 left and
            // right Super (the Windows keys): the same physical keys.
            309 | 312 => KeyCode::MetaRight,
            310 | 311 => KeyCode::MetaLeft,
            316 => KeyCode::PrintScreen,
            319 => KeyCode::ContextMenu,
            _ => return None,
        };
        Some(key)
    }
}

/// A key as `mugen.cfg` writes it: its name (`KeyL`) or its SDL 1.2 number (`108`). Absent for
/// a blank value, for 0 (no key), and for a name or number with no key here.
impl FromValue for KeyCode {
    fn from_value(value: &str) -> Option<Self> {
        let value = value.trim();
        KeyCode::from_name(value).or_else(|| ValueList::new(value).integer(0).and_then(KeyCode::from_config_code))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reads_stock_config_codes() {
        assert_eq!(KeyCode::from_config_code(273), Some(KeyCode::ArrowUp));
        assert_eq!(KeyCode::from_config_code(276), Some(KeyCode::ArrowLeft));
        assert_eq!(KeyCode::from_config_code(108), Some(KeyCode::KeyL));
        assert_eq!(KeyCode::from_config_code(282), Some(KeyCode::F1));
        assert_eq!(KeyCode::from_config_code(48), Some(KeyCode::Digit0));
        assert_eq!(KeyCode::from_config_code(265), Some(KeyCode::Numpad9));
        assert_eq!(KeyCode::from_config_code(296), Some(KeyCode::F15));
        assert_eq!(KeyCode::from_config_code(311), Some(KeyCode::MetaLeft));
        assert_eq!(KeyCode::from_config_code(0), None);
    }

    #[test]
    fn names_read_back_as_their_keys() {
        for key in KeyCode::ALL {
            assert_eq!(KeyCode::from_name(key.name()), Some(*key), "{key:?}");
        }
        assert_eq!(KeyCode::ALL.len(), 108);
    }

    #[test]
    fn labels_drop_the_prefix_of_letters_digits_and_arrows() {
        assert_eq!(KeyCode::KeyL.label(), "L");
        assert_eq!(KeyCode::Digit1.label(), "1");
        assert_eq!(KeyCode::ArrowRight.label(), "Right");
        assert_eq!(KeyCode::Comma.label(), "Comma");
        assert_eq!(KeyCode::Numpad1.label(), "Numpad1");
    }

    #[test]
    fn names_are_w3c_codes() {
        assert_eq!(KeyCode::ArrowUp.name(), "ArrowUp");
        assert_eq!(KeyCode::KeyL.name(), "KeyL");
        assert_eq!(KeyCode::Comma.name(), "Comma");
        assert_eq!(KeyCode::Digit5.name(), "Digit5");
        assert_eq!(KeyCode::from_name("arrowup"), Some(KeyCode::ArrowUp), "in any case");
        assert_eq!(KeyCode::from_name("Up"), None);
    }

    #[test]
    fn every_config_code_has_a_name() {
        let named = (0..=319).filter_map(KeyCode::from_config_code).count();
        // 311 and 312 are the same keys as 310 and 309.
        assert_eq!(named, KeyCode::ALL.len() + 2);
    }

    #[test]
    fn a_value_is_a_name_or_a_number() {
        assert_eq!(KeyCode::from_value("KeyL"), Some(KeyCode::KeyL));
        assert_eq!(KeyCode::from_value(" Enter "), Some(KeyCode::Enter));
        assert_eq!(KeyCode::from_value("108"), Some(KeyCode::KeyL));
        assert_eq!(KeyCode::from_value("0"), None, "no key");
        assert_eq!(KeyCode::from_value(""), None, "no key");
        assert_eq!(KeyCode::from_value("Jump"), None, "not a key");
    }
}
